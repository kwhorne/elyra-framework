//! The dispatch table: one request in, one response out.
//!
//! [`route`] is the whole IPC surface in reading order — the gate, then the
//! native routes in the order they were added, then the asset fallback. The
//! handlers themselves live next door ([`facades`](super::facades),
//! [`update`](super::update), [`assets`](super::assets)); what stays here is the
//! path → handler mapping, plus the two routes that need the shared state
//! directly: the event long-poll and command dispatch.

use std::borrow::Cow;
use std::sync::Arc;

use http_types::{header, Request, Response, StatusCode};

use crate::Error;

use super::assets::serve_asset;
use super::guard;
use super::guard::with_cors;
use super::protocol::{is_validation_bag, msgpack_err, msgpack_ok, panic_detail, Body};
use super::{
    facades, Runner, WindowRef, ABOUT_PATH, CMD_PREFIX, EVENTS_PATH, LIVE_PREFIX, LIVE_STOP_PATH,
};

pub(super) async fn route(
    runner: &Arc<Runner>,
    window: Option<&WindowRef>,
    request: Request<Vec<u8>>,
) -> Body {
    // The inspector's call log (RFC 0014): a command, a live query opened, an
    // assistant turn asked, each with its outcome, time and sizes.
    #[cfg(debug_assertions)]
    if let Some(command) = logged(request.uri().path()) {
        let client = request
            .headers()
            .get("x-elyra-client-id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let sent = request.body().len();
        let started = std::time::Instant::now();
        let response = route_inner(runner, window, request).await;
        if let Some(calls) = runner.ctx.try_get::<crate::inspector::Calls>() {
            calls.record(&client, call_row(runner, command, &response, started, sent));
        }
        return response;
    }
    route_inner(runner, window, request).await
}

/// What the call log names a path: `customers_update`, `live:customers_show`,
/// `assistant`. Other routes aren't logged (the inspector's own neither).
#[cfg(debug_assertions)]
fn logged(path: &str) -> Option<String> {
    if let Some(name) = path.strip_prefix(CMD_PREFIX) {
        return Some(name.to_owned());
    }
    if let Some(name) = path.strip_prefix(LIVE_PREFIX) {
        return Some(format!("live:{name}"));
    }
    (path == "/__assistant/prompt").then(|| "assistant".to_owned())
}

#[cfg(debug_assertions)]
fn call_row(
    runner: &Runner,
    command: String,
    response: &Body,
    started: std::time::Instant,
    sent: usize,
) -> crate::inspector::CallRow {
    let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok());
    // Every refusal and failure the shell answers says so in this header.
    let failed = header("x-elyra-status") == Some("error");
    let outcome = match (failed, header("x-elyra-error-kind")) {
        (false, _) => "ok".to_owned(),
        (true, Some(kind)) => kind.to_owned(),
        (true, None) => "error".to_owned(),
    };
    let name = command.strip_prefix("live:").unwrap_or(&command);
    let ability = matches!(outcome.as_str(), "denied" | "forbidden")
        .then(|| runner.registry.ability_of(name))
        .flatten()
        .map(str::to_owned);
    crate::inspector::CallRow {
        at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64),
        command,
        outcome,
        ms: started.elapsed().as_millis() as u64,
        sent,
        received: response.body().len(),
        ability,
    }
}

async fn route_inner(
    runner: &Arc<Runner>,
    window: Option<&WindowRef>,
    request: Request<Vec<u8>>,
) -> Body {
    // CORS preflight (only reachable from the cross-origin dev server).
    if request.method() == http_types::Method::OPTIONS {
        return guard::preflight(&runner.policy);
    }

    let path = request.uri().path().to_owned();

    // Token, capability, rate limit and body limits — see `guard`.
    if guard::is_native_route(&path) {
        // What the signed-in user may do, when the backend says (RFC 0010).
        #[cfg(feature = "backend")]
        let abilities = runner.ctx.try_get::<crate::abilities::Abilities>();
        #[cfg(feature = "backend")]
        let user = abilities
            .as_deref()
            .map(|a| a as &dyn crate::security::UserAbilities);
        #[cfg(not(feature = "backend"))]
        let user: Option<&dyn crate::security::UserAbilities> = None;
        let scope = window.map(|w| &w.scope);
        if let Some(denied) = guard::check(
            &runner.policy,
            &runner.registry,
            user,
            scope,
            &request,
            &path,
        ) {
            return with_cors(&runner.policy, denied);
        }
        // A client id belongs to the window that used it first (RFC 0016):
        // another window's events, assistant and live queries stay its own.
        if let Some(window) = window {
            let client = request
                .headers()
                .get("x-elyra-client-id")
                .and_then(|v| v.to_str().ok())
                .filter(|id| !id.is_empty());
            if client.is_some_and(|client| !runner.clients.claim(client, window.id)) {
                return with_cors(
                    &runner.policy,
                    super::protocol::error_response(
                        StatusCode::FORBIDDEN,
                        "forbidden",
                        "x-elyra-client-id belongs to another window",
                    ),
                );
            }
        }
    }

    if path == EVENTS_PATH {
        // One queue per webview: without a client id every window would race for
        // the same batch (see `crate::event`).
        let client = request
            .headers()
            .get("x-elyra-client-id")
            .and_then(|v| v.to_str().ok())
            .filter(|id| !id.is_empty())
            .map(str::to_owned);
        return with_cors(&runner.policy, serve_events(runner, client).await);
    }

    if path == ABOUT_PATH {
        return with_cors(&runner.policy, serve_about(runner));
    }

    // Translation strings and the locale choice: token-gated like every native
    // route, but no capability — they carry nothing a page can abuse.
    if path == "/__i18n" || path.starts_with("/__i18n/") {
        let op = path
            .trim_start_matches("/__i18n")
            .trim_start_matches('/')
            .to_owned();
        return with_cors(
            &runner.policy,
            facades::serve_i18n(runner, &op, request.into_body()),
        );
    }

    // The developer's inspector (RFC 0014): not compiled into a release, so
    // there these paths are unknown like any other.
    #[cfg(debug_assertions)]
    if let Some(op) = path.strip_prefix("/__inspector/") {
        let op = op.to_owned();
        let client = request
            .headers()
            .get("x-elyra-client-id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        // A task the developer pointed at (RFC 0035): the window's picture
        // comes from the event loop.
        if op == "task" {
            return with_cors(
                &runner.policy,
                super::inspector::task(runner, window, &client, request.body()).await,
            );
        }
        // The matrix's frames (RFC 0034) are opened by the event loop.
        if op == "matrix" {
            return with_cors(
                &runner.policy,
                super::inspector::matrix(runner, window, request.body()).await,
            );
        }
        return with_cors(
            &runner.policy,
            super::inspector::serve(runner, &op, &client, window, request.body()),
        );
    }

    // The page's errors (RFC 0033): kept and logged in every app; token-gated
    // like every native route, but no capability.
    if path == "/__page-error" {
        return with_cors(
            &runner.policy,
            super::diagnose::serve_page_error(runner, window, request.body()),
        );
    }

    // The diagnostics the user can send (RFC 0033).
    if let Some(op) = path.strip_prefix("/__diagnostics/") {
        let op = op.to_owned();
        return with_cors(&runner.policy, super::diagnose::serve(runner, &op).await);
    }

    // The app's menu items (RFC 0055): `set` changes one, `state` reads it.
    if let Some(op) = path.strip_prefix("/__menu/") {
        #[derive(serde::Deserialize)]
        struct Set {
            id: String,
            #[serde(flatten)]
            state: crate::menu::MenuState,
        }
        let menu = runner.ctx.try_get::<crate::menu::AppMenu>();
        let body = request.into_body();
        let answer = match (op, menu) {
            (_, None) => msgpack_err("this app has no menu".into()),
            ("set", Some(menu)) => match rmp_serde::from_slice::<Set>(&body) {
                Ok(set) => msgpack_ok(&menu.set(&set.id, set.state)),
                Err(e) => command_error(&Error::decode(e)),
            },
            ("state", Some(menu)) => match rmp_serde::from_slice::<String>(&body) {
                Ok(id) => msgpack_ok(&menu.state(&id)),
                Err(e) => command_error(&Error::decode(e)),
            },
            (op, Some(_)) => msgpack_err(format!("unknown menu op: {op}")),
        };
        return with_cors(&runner.policy, answer);
    }

    // The page as a PDF (RFC 0062): answered when the webview has made it.
    if path == "/__window/pdf" {
        return with_cors(
            &runner.policy,
            facades::serve_pdf(runner, window, request.into_body()).await,
        );
    }

    // The screens, and where the window is (RFC 0113): the event loop knows.
    if path == "/__window/screens" {
        return with_cors(&runner.policy, facades::serve_screens(runner, window).await);
    }

    if let Some(op) = path.strip_prefix("/__window/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            facades::serve_window(runner, window, &op, request.into_body()),
        );
    }

    if let Some(op) = path.strip_prefix("/__store/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            facades::serve_store(runner, &op, request.into_body()),
        );
    }

    // A list's saved views (RFC 0076): on the server when the app keeps them
    // there, else in the settings store.
    if let Some(op) = path.strip_prefix("/__views/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            serve_views(runner, &op, request.into_body()).await,
        );
    }

    if let Some(op) = path.strip_prefix("/__cache/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            facades::serve_cache(runner, &op, request.into_body()),
        );
    }

    if let Some(op) = path.strip_prefix("/__storage/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            facades::serve_storage(runner, &op, request.into_body()),
        );
    }

    if let Some(op) = path.strip_prefix("/__queue/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            facades::serve_queue(runner, &op, request.into_body()),
        );
    }

    // The documents the OS opened the app with (RFC 0052), handed out once,
    // and only to the main window: the popover and a Quick Look load the same
    // page and would otherwise take them first.
    if path == "/__documents/initial" {
        let main = match (window, &runner.primary) {
            (Some(window), Some(primary)) => &window.label == primary,
            _ => true,
        };
        let files = runner
            .ctx
            .try_get::<crate::documents::Documents>()
            .filter(|_| main)
            .map(|d| d.initial())
            .unwrap_or_default();
        return with_cors(&runner.policy, msgpack_ok(&files));
    }

    // What the notifications clicked before the page listened were about: to
    // the main window alone, as the documents are.
    if path == "/__notify/clicked" {
        let main = match (window, &runner.primary) {
            (Some(window), Some(primary)) => &window.label == primary,
            _ => true,
        };
        let clicked = runner
            .ctx
            .try_get::<crate::notifier::Clicks>()
            .filter(|_| main)
            .map(|c| c.take())
            .unwrap_or_default();
        return with_cors(&runner.policy, msgpack_ok(&clicked));
    }

    if let Some(op) = path.strip_prefix("/__deeplink/") {
        if op == "initial" {
            let url = runner
                .deep_link
                .as_deref()
                .and_then(crate::deeplink::url_in_args);
            return with_cors(&runner.policy, msgpack_ok(&url));
        }
        return with_cors(
            &runner.policy,
            msgpack_err(format!("unknown deeplink op: {op}")),
        );
    }

    // Without a backend there's no one to ask what the user may do: the app's
    // own grants are all there is (RFC 0010), so `can` hides nothing.
    #[cfg(not(feature = "backend"))]
    if matches!(
        path.as_str(),
        "/__auth/abilities" | "/__auth/abilities-refresh"
    ) {
        #[derive(serde::Serialize)]
        struct State {
            loaded: bool,
            abilities: [&'static str; 1],
            #[serde(skip_serializing_if = "Vec::is_empty")]
            masked: Vec<String>,
            /// This window's limits (RFC 0016).
            #[serde(skip_serializing_if = "Option::is_none")]
            window: Option<crate::security::WindowAbilities>,
        }
        return with_cors(
            &runner.policy,
            msgpack_ok(&State {
                loaded: true,
                abilities: ["*"],
                masked: runner.policy.mask().list(),
                window: window.and_then(|w| window_abilities(&w.scope, &runner.registry)),
            }),
        );
    }

    #[cfg(feature = "backend")]
    if let Some(op) = path.strip_prefix("/__auth/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            serve_auth(runner, window, &op, request.into_body()).await,
        );
    }

    // Presence (RFC 0015): each window joins and leaves for itself.
    #[cfg(feature = "backend")]
    if let Some(op) = path.strip_prefix("/__presence/") {
        let client = request
            .headers()
            .get("x-elyra-client-id")
            .and_then(|v| v.to_str().ok())
            .filter(|id| !id.is_empty())
            .unwrap_or(crate::event::DEFAULT_CLIENT)
            .to_owned();
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            serve_presence(runner, &op, &client, request.body()),
        );
    }

    // Private channels (RFC 0023): each window listens for itself.
    #[cfg(feature = "backend")]
    if let Some(op) = path.strip_prefix("/__listen/") {
        let client = request
            .headers()
            .get("x-elyra-client-id")
            .and_then(|v| v.to_str().ok())
            .filter(|id| !id.is_empty())
            .unwrap_or(crate::event::DEFAULT_CLIENT)
            .to_owned();
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            serve_listen(runner, &op, &client, request.body()),
        );
    }

    // The microphone (RFC 0032): a recording belongs to the window that
    // started it, by the client id the window claimed above.
    if let Some(op) = path.strip_prefix("/__mic/") {
        let client = request
            .headers()
            .get("x-elyra-client-id")
            .and_then(|v| v.to_str().ok())
            .filter(|id| !id.is_empty())
            .unwrap_or(crate::event::DEFAULT_CLIENT)
            .to_owned();
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            serve_microphone(runner, &op, &client, request.into_body()).await,
        );
    }

    // The app's assistant (RFC 0011): one conversation per window.
    #[cfg(feature = "ai")]
    if let Some(op) = path.strip_prefix("/__assistant/") {
        let client = request
            .headers()
            .get("x-elyra-client-id")
            .and_then(|v| v.to_str().ok())
            .filter(|id| !id.is_empty())
            .unwrap_or(crate::event::DEFAULT_CLIENT)
            .to_owned();
        let op = op.to_owned();
        // A suggestion's argument completed as it's typed: runs a command.
        if op == "complete" {
            return with_cors(
                &runner.policy,
                complete_for_assistant(runner, window, request.into_body()).await,
            );
        }
        return with_cors(
            &runner.policy,
            serve_assistant(runner, &op, &client, window, request.into_body()),
        );
    }

    #[cfg(feature = "autostart")]
    if let Some(op) = path.strip_prefix("/__autostart/") {
        let op = op.to_owned();
        return with_cors(&runner.policy, facades::serve_autostart(runner, &op));
    }

    #[cfg(feature = "sidecar")]
    if let Some(op) = path.strip_prefix("/__sidecar/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            facades::serve_sidecar(runner, &op, request.into_body()),
        );
    }

    #[cfg(feature = "updater")]
    if path == "/__update/check" {
        return with_cors(
            &runner.policy,
            super::update::serve_update_check(runner).await,
        );
    }
    #[cfg(feature = "updater")]
    if path == "/__update/install" {
        return with_cors(&runner.policy, super::update::serve_update_install(runner));
    }
    #[cfg(feature = "updater")]
    if path == "/__update/restart" {
        return with_cors(&runner.policy, super::update::serve_update_restart(runner));
    }

    #[cfg(feature = "system")]
    if let Some(op) = path.strip_prefix("/__sys/") {
        let op = op.to_owned();
        return with_cors(
            &runner.policy,
            facades::serve_system(&runner.policy, &runner.ctx, &op, request.into_body()).await,
        );
    }

    if path == "/__cancel" {
        if let Ok(id) = rmp_serde::from_slice::<String>(&request.into_body()) {
            let key = cancel_key(window, &id);
            if let Some(handle) = runner.cancellations.lock().remove(&key) {
                handle.abort();
            }
        }
        return with_cors(&runner.policy, msgpack_ok(&true));
    }

    if path.starts_with(LIVE_PREFIX) || path == LIVE_STOP_PATH {
        let client = request
            .headers()
            .get("x-elyra-client-id")
            .and_then(|v| v.to_str().ok())
            .filter(|id| !id.is_empty())
            .unwrap_or(crate::event::DEFAULT_CLIENT)
            .to_owned();
        let body = request.into_body();
        return with_cors(
            &runner.policy,
            serve_live(runner, &path, &client, window, body).await,
        );
    }

    if let Some(name) = path.strip_prefix(CMD_PREFIX) {
        let name = name.to_owned();
        let request_id = request
            .headers()
            .get("x-elyra-request-id")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        return with_cors(
            &runner.policy,
            serve_command(runner, &name, window, request_id, request.into_body()).await,
        );
    }

    serve_asset(runner, &path, &request)
}

/// Long-poll: block until the next event batch is ready, then respond. The
/// frontend reconnects immediately, giving a continuous binary stream.
///
/// `client` is the calling webview's id — each one gets its own queue, so an
/// emit reaches every window instead of whichever polled first.
async fn serve_events(runner: &Runner, client: Option<String>) -> Body {
    let batch = match &client {
        Some(id) => runner.bus.next_batch_for(id).await,
        None => runner.bus.next_batch().await,
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/msgpack")
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-elyra-status", "ok")
        .body(Cow::Owned(batch))
        .unwrap()
}

/// A window's ability limits for the runtime's `can`: its own, and in a
/// window that only reads (RFC 0041), the abilities only commands that may
/// write need.
fn window_abilities(
    scope: &crate::security::WindowScope,
    registry: &crate::command::CommandRegistry,
) -> Option<crate::security::WindowAbilities> {
    let mut limits = scope.abilities();
    if scope.is_read_only() {
        let limits = limits.get_or_insert_with(Default::default);
        limits.deny.extend(registry.write_only_abilities());
    }
    limits
}

/// A call's cancellation, by the window that made it: a window cancels only
/// its own calls, whatever id another's has.
fn cancel_key(window: Option<&WindowRef>, id: &str) -> String {
    format!(
        "{}\n{id}",
        window.map(|w| w.label.as_str()).unwrap_or_default()
    )
}

async fn serve_command(
    runner: &Runner,
    name: &str,
    window: Option<&WindowRef>,
    request_id: Option<String>,
    body: Vec<u8>,
) -> Body {
    // Always run the command on its own task, even when it isn't cancellable:
    // dispatching inline meant a panicking command (or a missing container
    // binding, which panics by design) dropped the responder without a reply, so
    // the frontend's `await invoke(..)` never settled — no error, no timeout.
    let registry = runner.registry.clone();
    let ctx = runner.ctx.clone();
    let owned_name = name.to_owned();
    let started = std::time::Instant::now();
    let body_len = body.len();
    let label = window.map(|w| w.label.clone());
    // A window that only reads (RFC 0041): the call runs as a live query's
    // re-run does, so a write in it fails.
    let read_only = window.is_some_and(|w| w.scope.is_read_only());
    let task = tokio::spawn(async move {
        let call = registry.dispatch_in(
            ctx,
            &owned_name,
            &body,
            crate::middleware::Origin::Frontend,
            label,
        );
        #[cfg(feature = "database")]
        if read_only {
            return elyra_db::live::track(Some(owned_name.as_str()), call)
                .await
                .0;
        }
        #[cfg(not(feature = "database"))]
        let _ = read_only;
        call.await
    });

    let request_id = request_id.map(|id| cancel_key(window, &id));
    if let Some(id) = &request_id {
        runner
            .cancellations
            .lock()
            .insert(id.clone(), task.abort_handle());
    }
    let joined = task.await;
    if let Some(id) = &request_id {
        runner.cancellations.lock().remove(id);
    }

    let result = match joined {
        Ok(result) => result,
        Err(e) if e.is_cancelled() => {
            return Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
                .header("x-elyra-status", "error")
                .header("x-elyra-error-kind", "cancelled")
                .body(Cow::Borrowed(b"command cancelled".as_slice()))
                .unwrap();
        }
        Err(e) => {
            // A panic inside the command. Report it as a normal error response so
            // the caller gets a rejection instead of hanging forever.
            let detail = panic_detail(e);
            crate::error!(target: "elyra::command", "`{name}` panicked: {detail}");
            return Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
                .header("x-elyra-status", "error")
                .header("x-elyra-error-kind", "panic")
                .body(Cow::Owned(
                    format!("command `{name}` panicked: {detail}").into_bytes(),
                ))
                .unwrap();
        }
    };
    match result {
        Ok(bytes) => {
            crate::debug!(
                target: "elyra::command",
                "{name} ok in {:?} ({body_len} B in, {} B out)",
                started.elapsed(),
                bytes.len()
            );
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/msgpack")
                .header("x-elyra-status", "ok")
                .body(Cow::Owned(bytes))
                .unwrap()
        }
        Err(err) => {
            crate::warn!(
                target: "elyra::command",
                "{name} failed in {:?}: {err}",
                started.elapsed()
            );
            // Tell the frontend *what kind* of failure this is, so a validation
            // bag can be turned into field errors without sniffing the string.
            command_error(&err)
        }
    }
}

/// `/__live/<command>` subscribes; `/__live-stop` (body: the id) ends one.
#[cfg(feature = "database")]
async fn serve_live(
    runner: &Runner,
    path: &str,
    client: &str,
    window: Option<&WindowRef>,
    body: Vec<u8>,
) -> Body {
    let Some(live) = runner.ctx.try_get::<crate::live::LiveRegistry>() else {
        return command_error(&Error::Command("live queries aren't set up".into()));
    };
    if path == LIVE_STOP_PATH {
        let stopped = rmp_serde::from_slice::<String>(&body)
            .map(|id| live.unsubscribe(client, &id))
            .unwrap_or(false);
        return msgpack_ok(&stopped);
    }
    let name = path.strip_prefix(LIVE_PREFIX).unwrap_or_default();
    let label = window.map(|w| w.label.clone());
    match live.subscribe_in(client, label, name, &body).await {
        Ok(subscribed) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/msgpack")
            .header("x-elyra-status", "ok")
            .body(Cow::Owned(crate::live::subscribed_body(&subscribed)))
            .unwrap(),
        Err(err) => {
            crate::warn!(target: "elyra::live", "subscribing to {name} failed: {err}");
            command_error(&err)
        }
    }
}

#[cfg(not(feature = "database"))]
async fn serve_live(
    _runner: &Runner,
    _path: &str,
    _client: &str,
    _window: Option<&WindowRef>,
    _body: Vec<u8>,
) -> Body {
    command_error(&Error::Command(
        "live queries need elyra's `database` feature".into(),
    ))
}

/// `POST /__auth/<op>` — sign in (`{ email, password }`), sign out, or the
/// state: an `AuthState` either way. A failure answers like a command's, so a
/// `422` reaches the frontend as a `ValidationError`. The token never does.
/// `/__presence/<op>` for window `client` (RFC 0015): `join` `{ channel }`
/// answers what's known of it now (the members follow on
/// `elyra:presence`); `leave` `{ channel }` answers whether the window had
/// it; `editing` `{ channel, editing }`, on a channel the window joined,
/// tells the others in it, and answers what's known of it now.
#[cfg(feature = "backend")]
fn serve_presence(runner: &Runner, op: &str, client: &str, body: &[u8]) -> Body {
    #[derive(serde::Deserialize)]
    struct One {
        channel: String,
        #[serde(default)]
        editing: bool,
    }
    let Some(presence) = runner.ctx.try_get::<crate::presence::Presence>() else {
        return command_error(&Error::Command(
            "this app joins no presence channels: Backend::presence([..])".into(),
        ));
    };
    // Following a colleague (RFC 0042).
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct FollowAsk {
        channel: String,
        user: String,
        allow: bool,
        route: Option<String>,
    }
    if matches!(
        op,
        "follow" | "unfollow" | "follow-answer" | "stop-followers" | "route" | "follow-state"
    ) {
        let ask: FollowAsk = rmp_serde::from_slice(body).unwrap_or_default();
        return match op {
            "follow" => match presence.follow(client, &ask.channel, &ask.user) {
                Ok(state) => msgpack_ok(&state),
                Err(why) => command_error(&Error::with_kind("denied", why)),
            },
            "unfollow" => {
                presence.unfollow(client);
                msgpack_ok(&presence.follow_state(client))
            }
            "follow-answer" => msgpack_ok(&presence.answer(&ask.channel, &ask.user, ask.allow)),
            "stop-followers" => {
                presence.stop_followers();
                msgpack_ok(&presence.follow_state(client))
            }
            "route" => {
                presence.route(ask.route);
                msgpack_ok(&true)
            }
            _ => msgpack_ok(&presence.follow_state(client)),
        };
    }
    let one: One = match rmp_serde::from_slice(body) {
        Ok(one) => one,
        Err(e) => return command_error(&Error::decode(e)),
    };
    match op {
        "join" => match presence.join(client, &one.channel) {
            Ok(state) => msgpack_ok(&state),
            Err(why) => command_error(&Error::with_kind("denied", why)),
        },
        "leave" => msgpack_ok(&presence.leave(client, &one.channel)),
        "editing" => match presence.editing(client, &one.channel, one.editing) {
            Ok(state) => msgpack_ok(&state),
            Err(why) => command_error(&Error::with_kind("denied", why)),
        },
        _ => command_error(&Error::Command(format!("unknown presence op: {op}"))),
    }
}

/// `/__listen/<op>` for window `client` (RFC 0023): `join` `{ channel }`
/// listens to a private channel and answers whether it's joined now (that
/// follows on `elyra:listening`, the events on `elyra:backend`); `leave`
/// `{ channel }` stops, and answers whether the window was listening.
#[cfg(feature = "backend")]
fn serve_listen(runner: &Runner, op: &str, client: &str, body: &[u8]) -> Body {
    #[derive(serde::Deserialize)]
    struct One {
        channel: String,
    }
    let Some(listening) = runner.ctx.try_get::<crate::listening::Listening>() else {
        return command_error(&Error::Command(
            "this app listens to no private channels: Backend::listen([..])".into(),
        ));
    };
    let one: One = match rmp_serde::from_slice(body) {
        Ok(one) => one,
        Err(e) => return command_error(&Error::decode(e)),
    };
    match op {
        "join" => match listening.listen(client, &one.channel) {
            Ok(state) => msgpack_ok(&state),
            Err(why) => command_error(&Error::with_kind("denied", why)),
        },
        "leave" => msgpack_ok(&listening.unlisten(client, &one.channel)),
        _ => command_error(&Error::Command(format!("unknown listen op: {op}"))),
    }
}

/// `/__assistant/complete` `{ prompt, argument, value }`: suggestions for a
/// suggestion's argument as the user types it, from its source, run as the
/// user in this window's limits. A prompt the window isn't offered is
/// refused (`denied`); a refused or failed source is no suggestions.
#[cfg(feature = "ai")]
async fn complete_for_assistant(
    runner: &Runner,
    window: Option<&WindowRef>,
    body: Vec<u8>,
) -> Body {
    #[derive(serde::Deserialize)]
    struct Complete {
        prompt: String,
        argument: String,
        #[serde(default)]
        value: String,
    }
    let Some(assistants) = runner.ctx.try_get::<crate::assistant::Assistants>() else {
        return command_error(&Error::Command(
            "this app has no assistant: App::assistant(..)".into(),
        ));
    };
    let ask: Complete = match rmp_serde::from_slice(&body) {
        Ok(ask) => ask,
        Err(e) => return command_error(&Error::decode(e)),
    };
    let scope = window.map(|w| w.scope.clone());
    match assistants
        .complete_in(scope.as_ref(), &ask.prompt, &ask.argument, &ask.value)
        .await
    {
        Ok(values) => msgpack_ok(&values),
        Err(why) => command_error(&Error::with_kind("denied", why)),
    }
}

/// `/__mic/<op>` for window `client` (RFC 0032): `start` (`{ max_seconds }`),
/// `stop` (the recording, a `ChosenFile`), `cancel`, and `transcribe`
/// (`{ file, language }`: the text).
async fn serve_microphone(runner: &Runner, op: &str, client: &str, body: Vec<u8>) -> Body {
    use crate::microphone::Microphone;
    #[derive(serde::Deserialize, Default)]
    struct Start {
        #[serde(default)]
        max_seconds: Option<u32>,
    }
    if op == "transcribe" {
        return transcribe(runner, body).await;
    }
    let Some(mic) = runner.ctx.try_get::<Microphone>() else {
        return command_error(&Error::Command(
            "this app has no microphone: App::microphone(why), with elyra's `microphone` feature"
                .into(),
        ));
    };
    let done = match op {
        "start" => {
            // An empty body is a start with no options.
            let start = if body.is_empty() {
                Ok(Start::default())
            } else {
                rmp_serde::from_slice::<Option<Start>>(&body).map(Option::unwrap_or_default)
            };
            let start = match start {
                Ok(start) => start,
                Err(e) => return command_error(&Error::decode(e)),
            };
            // Opening the input waits for the device, and stopping one waits
            // for its thread: off the async threads, both.
            let (mic, bus, client) = ((*mic).clone(), runner.bus.clone(), client.to_owned());
            blocking(move || mic.start(bus, &client, start.max_seconds))
                .await
                .map(|()| msgpack_ok(&true))
        }
        "stop" => mic.stop(client).await.map(|file| msgpack_ok(&file)),
        "cancel" => {
            let (mic, client) = ((*mic).clone(), client.to_owned());
            blocking(move || mic.cancel(&client))
                .await
                .map(|()| msgpack_ok(&true))
        }
        other => return msgpack_err(format!("unknown microphone op: {other}")),
    };
    done.unwrap_or_else(|e| command_error(&Error::Command(e)))
}

/// `work` on tokio's blocking threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(format!("the microphone's work stopped: {e}")))
}

/// `/__mic/transcribe` `{ file, language }`: a file the user chose or
/// recorded, as text, through the app's server (`Backend::transcription()`)
/// or the container's `Ai`.
#[cfg(feature = "ai")]
async fn transcribe(runner: &Runner, body: Vec<u8>) -> Body {
    #[derive(serde::Deserialize)]
    struct Transcribe {
        file: crate::files::ChosenFile,
        #[serde(default)]
        language: Option<String>,
    }
    let ask = match rmp_serde::from_slice::<Transcribe>(&body) {
        Ok(ask) => ask,
        Err(e) => return command_error(&Error::decode(e)),
    };
    match crate::microphone::transcribe(&runner.ctx, &ask.file, ask.language.as_deref()).await {
        Ok(text) => msgpack_ok(&text),
        Err(e) => command_error(&Error::Command(e)),
    }
}

#[cfg(not(feature = "ai"))]
async fn transcribe(_runner: &Runner, _body: Vec<u8>) -> Body {
    command_error(&Error::Command(
        "transcribing needs elyra's `ai` feature, and Backend::transcription()".into(),
    ))
}

/// `/__assistant/<op>` for window `client`: `prompt` (the user's text, or
/// `{ text, route }` with the window's route for its note, RFC 0013; the
/// answer arrives on `elyra:assistant`), `selected` (`{ kind, ids, route }`:
/// what the window has selected, for the next turn's note), `confirm`
/// (`{ id, accept }`), `stop`,
/// `reset`, `tools` (the names the user is offered), `prompts` (the
/// suggestions for an empty conversation; `complete` is served above), `source` (where the
/// model is reached) and `key` (keep the user's own key, or forget it with
/// `null`).
#[cfg(feature = "ai")]
fn serve_assistant(
    runner: &Runner,
    op: &str,
    client: &str,
    window: Option<&WindowRef>,
    body: Vec<u8>,
) -> Body {
    // The window's limits (RFC 0016): its tools, and each call checked again.
    let scope = window.map(|w| w.scope.clone());
    #[derive(serde::Deserialize)]
    struct Confirm {
        id: String,
        accept: bool,
    }
    #[derive(serde::Deserialize)]
    struct Selected {
        kind: String,
        ids: Vec<serde_json::Value>,
        route: Option<String>,
        /// How many are selected, when `ids` are the first of them (RFC 0077).
        #[serde(default)]
        total: Option<usize>,
    }
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Prompt {
        Text(String),
        Turn { text: String, route: Option<String> },
    }
    let Some(assistants) = runner.ctx.try_get::<crate::assistant::Assistants>() else {
        return command_error(&Error::Command(
            "this app has no assistant: App::assistant(Assistant::new()..)".into(),
        ));
    };
    match op {
        "prompt" => match rmp_serde::from_slice::<Prompt>(&body) {
            Ok(prompt) => match match prompt {
                Prompt::Text(text) => {
                    assistants.start(runner.bus.clone(), client, scope, text, None)
                }
                Prompt::Turn { text, route } => {
                    assistants.start(runner.bus.clone(), client, scope, text, route)
                }
            } {
                Ok(()) => msgpack_ok(&true),
                Err(busy) => command_error(&Error::Command(busy)),
            },
            Err(e) => command_error(&Error::decode(e)),
        },
        "selected" => match rmp_serde::from_slice::<Selected>(&body) {
            Ok(s) => match assistants.select(client, s.route, &s.kind, s.ids, s.total) {
                Ok(()) => msgpack_ok(&true),
                Err(e) => command_error(&Error::Command(e)),
            },
            Err(e) => command_error(&Error::decode(e)),
        },
        "confirm" => match rmp_serde::from_slice::<Confirm>(&body) {
            Ok(c) => msgpack_ok(&assistants.answer(client, &c.id, c.accept)),
            Err(e) => command_error(&Error::decode(e)),
        },
        "stop" => {
            let stopped = assistants.stop(client);
            if stopped {
                let _ = runner.bus.emit_to(
                    client,
                    crate::assistant::CHANNEL,
                    &crate::assistant::AssistantEvent::Stopped,
                );
            }
            msgpack_ok(&stopped)
        }
        "reset" => {
            assistants.reset(client);
            msgpack_ok(&true)
        }
        "tools" => msgpack_ok(&assistants.tools_in(scope.as_ref())),
        // What the panel suggests before the first message.
        "prompts" => msgpack_ok(&assistants.prompts_in(scope.as_ref())),
        "source" => msgpack_ok(&assistants.source()),
        // Write-only: the key is never sent back.
        "key" => match rmp_serde::from_slice::<Option<String>>(&body) {
            Ok(key) => match assistants.set_key(key.as_deref()) {
                Ok(kept) => msgpack_ok(&kept),
                Err(e) => command_error(&Error::Command(e)),
            },
            Err(e) => command_error(&Error::decode(e)),
        },
        _ => msgpack_err(format!("unknown assistant op: {op}")),
    }
}

#[cfg(feature = "backend")]
async fn serve_auth(runner: &Runner, window: Option<&WindowRef>, op: &str, body: Vec<u8>) -> Body {
    #[derive(serde::Deserialize)]
    struct SignIn {
        email: String,
        password: String,
    }
    #[derive(serde::Deserialize)]
    struct OneServer {
        server: String,
    }
    #[derive(serde::Deserialize)]
    struct OneWorkspace {
        server: String,
        workspace: String,
    }
    // What the signed-in user may do (RFC 0010): answered by an app without a
    // backend too, whose own grants are all there is.
    if matches!(op, "abilities" | "abilities-refresh") {
        return serve_abilities(runner, window, op).await;
    }
    let Some(auth) = runner.ctx.try_get::<crate::auth::Auth>() else {
        return command_error(&Error::Command(
            "this app has no backend: App::backend(Backend::new(url))".into(),
        ));
    };
    let outcome = match op {
        "sign-in" => match rmp_serde::from_slice::<SignIn>(&body) {
            Ok(a) => auth
                .sign_in(&a.email, &a.password)
                .await
                .map(|_| auth.state())
                .map_err(Error::from),
            Err(e) => Err(Error::decode(e)),
        },
        "sign-out" => auth
            .sign_out()
            .await
            .map(|()| signed_out_state(&auth))
            .map_err(Error::from),
        // The broadcasting connection's state (RFC 0006), for the runtime's
        // `broadcasting` store; `offline` when the app doesn't listen.
        "broadcasting" => {
            let state = runner
                .ctx
                .try_get::<crate::broadcasting::Broadcaster>()
                .map_or(crate::broadcasting::State::Offline, |b| b.state());
            return msgpack_ok(&serde_json::json!({ "state": state }));
        }
        // Sign out though writes wait: they're dropped (RFC 0007).
        "sign-out-discarding" => auth
            .sign_out_discarding()
            .await
            .map(|()| signed_out_state(&auth))
            .map_err(Error::from),
        // Several servers (RFC 0022): the list, and switching between them or
        // leaving one, or all. Signing in to one is the app's own (Rust).
        "accounts" => return msgpack_ok(&auth.accounts_state()),
        "switch" | "sign-out-of" | "sign-out-of-discarding" => {
            match rmp_serde::from_slice::<OneServer>(&body) {
                Ok(one) => {
                    let done = match op {
                        "switch" => auth.switch_to(&one.server).await,
                        "sign-out-of" => auth.sign_out_of(&one.server).await,
                        _ => auth.sign_out_of_discarding(&one.server).await.map(|_| ()),
                    };
                    done.map(|()| signed_out_state(&auth)).map_err(Error::from)
                }
                Err(e) => Err(Error::decode(e)),
            }
        }
        // A token per workspace (RFC 0031): another in use, or one left.
        "switch-workspace" | "sign-out-of-workspace" => {
            match rmp_serde::from_slice::<OneWorkspace>(&body) {
                Ok(one) => {
                    let done = if op == "switch-workspace" {
                        auth.switch_workspace(&one.server, &one.workspace).await
                    } else {
                        auth.sign_out_of_workspace(&one.server, &one.workspace)
                            .await
                    };
                    done.map(|()| signed_out_state(&auth)).map_err(Error::from)
                }
                Err(e) => Err(Error::decode(e)),
            }
        }
        "sign-out-all" => auth
            .sign_out_all()
            .await
            .map(|()| signed_out_state(&auth))
            .map_err(Error::from),
        "sign-out-all-discarding" => auth
            .sign_out_all_discarding()
            .await
            .map(|_| signed_out_state(&auth))
            .map_err(Error::from),
        // Laravel's notifications (RFC 0008): the list, and reading it.
        "notifications"
        | "notifications-refresh"
        | "notifications-more"
        | "notifications-read"
        | "notifications-read-all" => return serve_notifications(runner, op, &body).await,
        // Files (RFC 0009): uploads and downloads while they run.
        "transfers" | "transfer-cancel" => return serve_transfers(runner, op, &body),
        // Files edited in their own apps (RFC 0038): the list, and what the
        // user does with one. The page names an editing, never a path.
        #[cfg(feature = "system")]
        "editing"
        | "editing-show"
        | "editing-reveal"
        | "editing-finish"
        | "editing-discard"
        | "editing-keep-mine"
        | "editing-take-theirs" => return serve_editing(runner, op, &body).await,
        // Writes shown before the server answers (RFC 0039): which records.
        "pending" => {
            return match runner.ctx.try_get::<crate::backend::Backend>() {
                Some(backend) => msgpack_ok(&backend.pending_shown()),
                None => msgpack_ok(&serde_json::json!({})),
            }
        }
        // Working offline (RFC 0007): the connection, and the outbox.
        #[cfg(all(feature = "backend", feature = "database"))]
        "connection" | "outbox" | "outbox-retry" | "outbox-discard" | "outbox-keep-mine"
        | "outbox-take-theirs" => return serve_offline(runner, op, &body).await,
        "state" => {
            // Signed in from an earlier run: read the user once.
            if auth.is_signed_in() && auth.state().user.is_none() {
                let _ = auth.user::<serde_json::Value>().await;
            }
            Ok(auth.state())
        }
        other => Err(Error::Command(format!("unknown auth op: {other}"))),
    };
    match outcome {
        Ok(state) => msgpack_ok(&state),
        Err(e) => command_error(&e),
    }
}

/// The state after a sign-out that may have left another server active: its
/// reason only when nobody is signed in any more.
#[cfg(feature = "backend")]
fn signed_out_state(auth: &crate::auth::Auth) -> crate::auth::AuthState {
    let mut state = auth.state();
    if !state.signed_in {
        state.reason = Some("signed-out".into());
    }
    state
}

/// The user's abilities, for the runtime's `can` and `abilities` stores:
/// read once, then followed on `elyra:abilities`. The page may read them and
/// ask for them again, nothing else. An app without `Backend::abilities()`
/// answers `*`: there, the app's own grants are all there is, and the guard
/// enforces them.
#[cfg(feature = "backend")]
async fn serve_abilities(runner: &Runner, window: Option<&WindowRef>, op: &str) -> Body {
    use crate::abilities::{Abilities, AbilitiesState};
    // This window's limits (RFC 0016), for `can`: the events that follow a
    // change go to every window without them, and the runtime keeps these.
    let limits = window.and_then(|w| window_abilities(&w.scope, &runner.registry));
    let Some(abilities) = runner.ctx.try_get::<Abilities>() else {
        return msgpack_ok(&AbilitiesState {
            loaded: true,
            abilities: vec!["*".into()],
            masked: runner.policy.mask().list(),
            window: limits,
        });
    };
    if op == "abilities-refresh" {
        if let Err(e) = abilities.refresh().await {
            return command_error(&Error::from(e));
        }
    }
    let mut state = abilities.state();
    state.window = limits;
    msgpack_ok(&state)
}

/// The transfers, for the runtime's `transfers` store: read once, then
/// followed on `elyra:transfers`. The page may list them and cancel one,
/// nothing else.
#[cfg(feature = "backend")]
fn serve_transfers(runner: &Runner, op: &str, body: &[u8]) -> Body {
    use crate::transfers::Transfers;
    #[derive(serde::Deserialize)]
    struct One {
        id: String,
    }
    let Some(transfers) = runner.ctx.try_get::<Transfers>() else {
        return msgpack_ok(&Vec::<crate::transfers::Transfer>::new());
    };
    if op == "transfer-cancel" {
        match rmp_serde::from_slice::<One>(body) {
            Ok(one) => {
                transfers.cancel(&one.id);
            }
            Err(e) => return command_error(&Error::decode(e)),
        }
    }
    msgpack_ok(&transfers.list())
}

#[cfg(all(feature = "backend", feature = "system"))]
async fn serve_editing(runner: &Runner, op: &str, body: &[u8]) -> Body {
    use crate::editing::{Editing, Editings};
    #[derive(serde::Deserialize)]
    struct One {
        id: String,
    }
    let Some(editings) = runner.ctx.try_get::<Editings>() else {
        return msgpack_ok(&Vec::<Editing>::new());
    };
    if op != "editing" {
        let one = match rmp_serde::from_slice::<One>(body) {
            Ok(one) => one,
            Err(e) => return command_error(&Error::decode(e)),
        };
        let backend = runner.ctx.try_get::<crate::backend::Backend>();
        let done: Result<(), Error> = match (op, backend) {
            ("editing-show", _) => editings.show(&one.id).map_err(Error::Command),
            ("editing-reveal", _) => editings.reveal(&one.id).map_err(Error::Command),
            ("editing-finish", _) => editings.finish(&one.id, false).map_err(Error::from),
            ("editing-discard", _) => editings.finish(&one.id, true).map_err(Error::from),
            ("editing-keep-mine", Some(backend)) => editings
                .keep_mine(&backend, &one.id)
                .await
                .map_err(Error::from),
            ("editing-take-theirs", Some(backend)) => editings
                .take_theirs(&backend, &one.id)
                .await
                .map_err(Error::from),
            _ => Err(Error::Command("no backend".into())),
        };
        if let Err(e) = done {
            return command_error(&e);
        }
    }
    msgpack_ok(&editings.list())
}

/// The notifications, for the runtime's `notifications` store: read once
/// (from the server, the first time), then followed on `elyra:notifications`.
/// The page may read the list and mark it read, nothing else. Without
/// `.notifications()`, there are none.
#[cfg(feature = "backend")]
async fn serve_notifications(runner: &Runner, op: &str, body: &[u8]) -> Body {
    use crate::notifications::{Notifications, NotificationsState};
    #[derive(serde::Deserialize)]
    struct One {
        id: String,
    }
    let Some(notifications) = runner.ctx.try_get::<Notifications>() else {
        return msgpack_ok(&NotificationsState::default());
    };
    let done = match op {
        "notifications" if notifications.loaded() => Ok(()),
        "notifications" | "notifications-refresh" => notifications.refresh().await.map(|_| ()),
        "notifications-more" => notifications.more().await.map(|_| ()),
        "notifications-read-all" => notifications.mark_all_read().await,
        _ => match rmp_serde::from_slice::<One>(body) {
            Ok(one) => notifications.mark_read(&one.id).await,
            Err(e) => return command_error(&Error::decode(e)),
        },
    };
    // Not signed in yet, or offline with nothing kept: the list is empty, not
    // an error, when the page only asked to see it.
    match done {
        Err(e) if op != "notifications" => command_error(&Error::from(e)),
        _ => msgpack_ok(&notifications.state()),
    }
}

/// The connection's state and the outbox, for the runtime's `connection` and
/// `outbox` stores. The page lists, retries and discards; it can't add a write
/// or change one's method or path — a retry may change the body only, as
/// saving the form again would.
#[cfg(all(feature = "backend", feature = "database"))]
async fn serve_offline(runner: &Runner, op: &str, body: &[u8]) -> Body {
    use crate::offline::{Connection, ConnectionState, Outbox};
    #[derive(serde::Deserialize)]
    struct Item {
        id: i64,
        #[serde(default)]
        body: Option<serde_json::Value>,
    }
    if op == "connection" {
        let state = runner
            .ctx
            .try_get::<crate::backend::Backend>()
            .and_then(|b| b.connection())
            .unwrap_or(ConnectionState {
                state: Connection::Online,
                since: None,
                pending: 0,
                failed: 0,
                simulated: false,
            });
        return msgpack_ok(&state);
    }
    let Some(outbox) = runner.ctx.try_get::<Outbox>() else {
        if op == "outbox" {
            return msgpack_ok(&Vec::<crate::offline::OutboxItem>::new());
        }
        return command_error(&Error::Command(
            "this app doesn't work offline: Backend::offline()".into(),
        ));
    };
    if op != "outbox" {
        let item = match rmp_serde::from_slice::<Item>(body) {
            Ok(item) => item,
            Err(e) => return command_error(&Error::decode(e)),
        };
        let done = match op {
            "outbox-retry" => outbox.retry(item.id, item.body).await,
            "outbox-discard" => outbox.discard(item.id).await,
            "outbox-keep-mine" => outbox.keep_mine(item.id).await,
            _ => outbox.take_theirs(item.id).await,
        };
        if let Err(e) = done {
            return command_error(&Error::from(e));
        }
    }
    msgpack_ok(&outbox.items().await)
}

/// A command's error as a response: the message, and whether it's a
/// validation bag, so the frontend can show it per field.
/// What `/__views/` is sent: the list, and for a write the view's id, its
/// name, what it asks and whether it's shared.
#[derive(serde::Deserialize)]
struct ViewsArgs {
    list: String,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    view: Option<serde_json::Value>,
    #[serde(default)]
    shared: Option<bool>,
}

/// `POST /__views/{list,save,update,remove}` (RFC 0076).
async fn serve_views(runner: &Runner, op: &str, body: Vec<u8>) -> Body {
    let args: ViewsArgs = match rmp_serde::from_slice(&body) {
        Ok(args) => args,
        Err(e) => return command_error(&Error::decode(e)),
    };
    let list = args.list.as_str();
    let id = args.id.clone().unwrap_or_default();
    let view = args.view.clone().unwrap_or(serde_json::Value::Null);
    let change = crate::views::ViewChange {
        name: args.name.clone(),
        definition: args.view.clone(),
        shared: args.shared,
    };
    #[cfg(feature = "backend")]
    if let Some(views) = runner.ctx.try_get::<crate::views::Views>() {
        let answer: crate::Result<serde_json::Value> = match op {
            "list" => views
                .list(list)
                .await
                .map(|v| serde_json::to_value(v).unwrap_or_default()),
            "save" => {
                let name = args.name.clone().unwrap_or_default();
                views
                    .save(list, &name, &view, args.shared.unwrap_or(false))
                    .await
            }
            "update" => views.update(list, &id, &change).await,
            "remove" => views
                .remove(list, &id)
                .await
                .map(|()| serde_json::Value::Null),
            other => return msgpack_err(format!("unknown views op: {other}")),
        };
        return match answer {
            Ok(value) => msgpack_ok(&value),
            Err(e) => command_error(&e),
        };
    }
    let Some(store) = runner.ctx.try_get::<crate::store::Store>() else {
        return msgpack_err("store unavailable".into());
    };
    let answer: crate::Result<serde_json::Value> = match op {
        "list" => {
            Ok(serde_json::to_value(crate::views::local::list(&store, list)).unwrap_or_default())
        }
        "save" => crate::views::local::save(
            &store,
            list,
            args.name.as_deref().unwrap_or_default(),
            &view,
        ),
        "update" => crate::views::local::update(&store, list, &id, &change),
        "remove" => {
            crate::views::local::remove(&store, list, &id);
            Ok(serde_json::Value::Null)
        }
        other => return msgpack_err(format!("unknown views op: {other}")),
    };
    match answer {
        Ok(value) => msgpack_ok(&value),
        Err(e) => command_error(&e),
    }
}

fn command_error(err: &Error) -> Body {
    let message = err.to_string();
    let kind = match err.kind() {
        Some(kind) => kind,
        None if is_validation_bag(&message) => "validation",
        None => "command",
    };
    Response::builder()
        .status(StatusCode::INTERNAL_SERVER_ERROR)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-elyra-status", "error")
        .header("x-elyra-error-kind", kind)
        .body(Cow::Owned(message.into_bytes()))
        .unwrap()
}

/// Serve the app's About metadata as MessagePack (named map -> object).
fn serve_about(runner: &Runner) -> Body {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/msgpack")
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-elyra-status", "ok")
        .body(Cow::Owned(runner.about.to_msgpack()))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(err: &Error) -> String {
        command_error(err)
            .headers()
            .get("x-elyra-error-kind")
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn an_errors_kind_reaches_the_frontend() {
        assert_eq!(
            kind_of(&Error::with_kind("offline", "no connection")),
            "offline"
        );
        assert_eq!(
            kind_of(&Error::Command(r#"{"email":["Taken."]}"#.into())),
            "validation"
        );
        assert_eq!(kind_of(&Error::Command("nope".into())), "command");
        let body = command_error(&Error::with_kind("offline", "no connection"));
        assert_eq!(
            &body.body()[..],
            b"no connection",
            "the message stays verbatim"
        );
    }
}
