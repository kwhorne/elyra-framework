//! The native shell: tao window + wry webview + the `elyra://` custom protocol.
//!
//! Everything the frontend touches lives under a single origin,
//! `elyra://localhost` — the app is served from `/`, commands from `/__cmd/*`,
//! and the event stream from `/__events`. Same origin means no CORS, no
//! preflight, no `data:`-URL games.
//!
//! ## The map
//!
//! | Module | Concern |
//! |---|---|
//! | `guard` | **Who may call what**: token, capabilities, rate limits, body limits, CORS, CSP |
//! | `protocol` | The MessagePack success/error shapes and the `x-elyra-*` headers |
//! | `router` | The path → handler dispatch table, plus events and command dispatch |
//! | `facades` | `/__store`, `/__cache`, `/__storage`, `/__queue`, `/__window`, `/__sys`, `/__sidecar`, `/__autostart` |
//! | `update` | The updater routes and the `elyra:update` phase stream |
//! | `assets` | The embedded frontend: `ETag`, conditional requests, byte ranges |
//! | `webview` | The tao event loop, window construction, the app menu |
//!
//! Access control is `guard` and nothing else. A handler in `facades` or
//! `router` never re-decides whether a caller is allowed in — it is reached only
//! after `guard::check` passed the request — which is the point of keeping it
//! in a file small enough to audit in one sitting.

mod assets;
/// A coding agent's questions (RFC 0026): debug builds only.
#[cfg(all(debug_assertions, feature = "gui"))]
mod dev;
mod diagnose;
mod facades;
mod guard;
pub(crate) use guard::command_denied;
#[cfg(debug_assertions)]
pub(crate) mod inspector;
/// The window's page as a PDF (RFC 0062).
#[cfg(feature = "gui")]
mod pdf;
/// A window's picture for a coding agent (RFC 0026): debug builds only.
#[cfg(all(debug_assertions, feature = "gui"))]
mod picture;
mod protocol;
mod router;
#[cfg(feature = "updater")]
mod update;
/// The event loop and its windows (RFC 0054: the `gui` feature).
#[cfg(feature = "gui")]
mod webview;

use std::borrow::Cow;
use std::sync::Arc;

use http_types::{Request, Response};

use crate::about::AboutInfo;
use crate::assets::AssetResolver;
use crate::command::CommandRegistry;
use crate::container::Ctx;
use crate::event::EventBus;
use crate::security::Policy;

#[cfg(feature = "gui")]
pub(crate) use webview::run;

const SCHEME: &str = "elyra";
const CMD_PREFIX: &str = "/__cmd/";
/// `/__live/<command>` subscribes to a live command (RFC 0002).
const LIVE_PREFIX: &str = "/__live/";
/// Ends a live subscription; the body is its id.
const LIVE_STOP_PATH: &str = "/__live-stop";
const EVENTS_PATH: &str = "/__events";
const ABOUT_PATH: &str = "/__about";

/// Menu id of the built-in "About <App>" item; clicking it opens the dialog.
/// Not feature-gated: the app menu is rendered on every platform now, so this is
/// reachable without `tray` and outside macOS.
const ABOUT_MENU_ID: &str = "__elyra_about";

/// Shared state captured by the protocol handler.
struct Runner {
    registry: Arc<CommandRegistry>,
    ctx: Ctx,
    bus: EventBus,
    assets: Option<AssetResolver>,
    /// The IPC runtime. `None` in the test harness, which already runs inside one.
    rt: Option<tokio::runtime::Runtime>,
    about: AboutInfo,
    /// The registered deep-link scheme (e.g. "myapp"), if any.
    deep_link: Option<String>,
    /// Optional Content-Security-Policy for HTML responses.
    csp: Option<String>,
    /// Origin/token gating + the `shell.open` and sidecar allowlists.
    policy: Policy,
    /// The app-provided menu (installed per window outside macOS).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    menu: Option<crate::menu::Menu>,
    /// Abort handles for in-flight commands that carried a request id, so the
    /// frontend can cancel a slow/long-running command.
    cancellations: parking_lot::Mutex<std::collections::HashMap<String, tokio::task::AbortHandle>>,
    /// Which window each `x-elyra-client-id` belongs to (RFC 0016).
    clients: Clients,
    /// The app's icon, for its windows (RFC 0028).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    icon: Option<crate::Icon>,
    /// The label of the app's main window, its first: the one the documents
    /// the OS opened the app with go to (RFC 0052), not the popover's or a
    /// Quick Look's, which load the same page.
    primary: Option<String>,
}

/// The window a request came from (RFC 0016): known by the window's own
/// protocol handler, which the page can't change, never by a header.
pub(crate) struct WindowRef {
    /// Unique for this run, so two windows with one label stay apart.
    pub(crate) id: u64,
    pub(crate) label: String,
    pub(crate) scope: crate::security::WindowScope,
    /// The native window, for `/__window/*`; `None` in the test harness.
    pub(crate) native: Option<crate::window::NativeId>,
}

impl WindowRef {
    pub(crate) fn new(
        label: &str,
        scope: crate::security::WindowScope,
        native: Option<crate::window::NativeId>,
    ) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            label: label.to_owned(),
            scope,
            native,
        }
    }
}

/// The client ids each window has used. The runtime makes its id up, so
/// without this a page could send another window's id and read that
/// window's events or answer its assistant's questions. An id belongs to the
/// window that used it first.
#[derive(Default)]
struct Clients(parking_lot::Mutex<ClientsInner>);

#[derive(Default)]
struct ClientsInner {
    owner: std::collections::HashMap<String, u64>,
    /// Each window's ids, oldest first, so a window reloading many times
    /// doesn't grow the map without end.
    of: std::collections::HashMap<u64, std::collections::VecDeque<String>>,
    /// The native windows' ids, to release one when it closes.
    native: std::collections::HashMap<crate::window::NativeId, u64>,
}

/// How many client ids a window keeps (a reload makes a new one).
const CLIENTS_PER_WINDOW: usize = 16;

impl Clients {
    /// Whether `client` may be used by `window`: unused yet (it is now
    /// `window`'s), or already `window`'s.
    fn claim(&self, client: &str, window: u64) -> bool {
        let mut inner = self.0.lock();
        match inner.owner.get(client) {
            Some(owner) => *owner == window,
            None => {
                inner.owner.insert(client.to_owned(), window);
                let ids = inner.of.entry(window).or_default();
                ids.push_back(client.to_owned());
                if ids.len() > CLIENTS_PER_WINDOW {
                    if let Some(old) = ids.pop_front() {
                        inner.owner.remove(&old);
                    }
                }
                true
            }
        }
    }

    /// `window` closed: its ids are free again. Answers them.
    fn release(&self, window: u64) -> Vec<String> {
        let mut inner = self.0.lock();
        let ids: Vec<String> = inner.of.remove(&window).unwrap_or_default().into();
        for id in &ids {
            inner.owner.remove(id);
        }
        ids
    }

    /// Remember which native window `window` is.
    fn adopt(&self, native: crate::window::NativeId, window: u64) {
        self.0.lock().native.insert(native, window);
    }

    /// The client ids window `window`'s pages have used, oldest first.
    fn of(&self, window: u64) -> Vec<String> {
        self.0
            .lock()
            .of
            .get(&window)
            .map(|ids| ids.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The client ids native window `native`'s pages have used, oldest first
    /// (RFC 0026: its calls, for a coding agent; RFC 0032: whose recording
    /// stops when it's hidden).
    fn of_native(&self, native: crate::window::NativeId) -> Vec<String> {
        let window = self.0.lock().native.get(&native).copied();
        window.map(|window| self.of(window)).unwrap_or_default()
    }

    /// The native window `native` closed.
    fn release_native(&self, native: crate::window::NativeId) -> Vec<String> {
        let window = self.0.lock().native.remove(&native);
        window
            .map(|window| self.release(window))
            .unwrap_or_default()
    }
}

/// A window-less harness around the real `router::route` pipeline, for tests.
///
/// The IPC surface (token gating, capabilities, body limits, asset caching,
/// command dispatch) is the most security-sensitive code in the framework and had
/// no tests because it seemed to require `tao`/`wry`. It doesn't: `route` only
/// needs the shared state.
///
/// [`handle`](Self::handle) sends a request as the app's grant allows it;
/// [`window`](Self::window) and [`handle_in`](Self::handle_in) send one from
/// a window with its own limits (RFC 0016), as its protocol handler would.
#[doc(hidden)]
pub struct TestShell {
    runner: Arc<Runner>,
    windows: std::collections::HashMap<String, Arc<WindowRef>>,
}

impl TestShell {
    /// Build a harness from a prepared app.
    pub fn new(prepared: crate::app::Prepared) -> Self {
        Self {
            runner: Arc::new(Runner {
                registry: prepared.registry,
                ctx: prepared.ctx,
                bus: prepared.bus,
                assets: prepared.assets,
                rt: None,
                about: prepared.about,
                deep_link: prepared.deep_link,
                csp: prepared.csp,
                policy: prepared.policy,
                menu: prepared.menu.clone(),
                cancellations: parking_lot::Mutex::new(std::collections::HashMap::new()),
                clients: Clients::default(),
                icon: prepared.icon,
                primary: prepared.windows.first().map(|w| w.label.clone()),
            }),
            windows: std::collections::HashMap::new(),
        }
    }

    /// A window the requests of [`handle_in`](Self::handle_in) come from,
    /// with `config`'s label and limits.
    pub fn window(mut self, config: crate::window::WindowConfig) -> Self {
        let window = WindowRef::new(&config.label, config.scope, None);
        self.windows.insert(config.label, Arc::new(window));
        self
    }

    /// Close window `label`: the client ids it used are free again, and
    /// its recording (RFC 0032) is dropped.
    pub fn close(&self, label: &str) {
        if let Some(window) = self.windows.get(label) {
            let ids = self.runner.clients.release(window.id);
            closed(&self.runner, &ids);
        }
    }

    /// Hide window `label`, as a tray app's close button or a popover
    /// clicked away from does: its page stays, its recording (RFC 0032)
    /// stops.
    pub fn hide(&self, label: &str) {
        if let Some(window) = self.windows.get(label) {
            let ids = self.runner.clients.of(window.id);
            hidden(&self.runner, &ids);
        }
    }

    /// This run's IPC token (what the webview would be handed).
    pub fn token(&self) -> &str {
        self.runner.policy.token()
    }

    /// The scripts each page is given before its own (RFC 0026: a debug
    /// build's coding-agent script is one; a release has none of it).
    pub fn page_scripts(&self) -> Vec<&'static str> {
        #[cfg(feature = "gui")]
        return vec![webview::agent_script()];
        #[cfg(not(feature = "gui"))]
        Vec::new()
    }

    /// Run a request through the protocol handler.
    pub async fn handle(&self, request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
        router::route(&self.runner, None, request).await
    }

    /// Run a request through window `label`'s protocol handler (registered
    /// with [`window`](Self::window)).
    ///
    /// # Panics
    /// When no window is called `label`.
    pub async fn handle_in(
        &self,
        label: &str,
        request: Request<Vec<u8>>,
    ) -> Response<Cow<'static, [u8]>> {
        let window = self
            .windows
            .get(label)
            .unwrap_or_else(|| panic!("no window `{label}`: add it with TestShell::window"));
        router::route(&self.runner, Some(window), request).await
    }
}

/// A window whose pages used `clients` closed: what it started stops.
fn closed(runner: &Runner, clients: &[String]) {
    if let Some(mic) = runner.ctx.try_get::<crate::microphone::Microphone>() {
        mic.released(clients);
    }
    // Its channels left, and its following ended, now rather than at the
    // next sweep: another window or a browser tab on the channel keeps the
    // server from saying it left (RFC 0042).
    #[cfg(feature = "backend")]
    if let Some(presence) = runner.ctx.try_get::<crate::presence::Presence>() {
        presence.closed(clients);
    }
}

/// A window whose pages used `clients` was hidden, its page kept: no one
/// sees it record, so a recording of its stops (RFC 0032).
fn hidden(runner: &Runner, clients: &[String]) {
    if let Some(mic) = runner.ctx.try_get::<crate::microphone::Microphone>() {
        mic.hidden(&runner.bus, clients);
    }
}

/// The runtime handle IPC work is spawned onto: the shell's own runtime in a real
/// app, or the ambient one under the test harness.
fn ipc_handle(runner: &Arc<Runner>) -> tokio::runtime::Handle {
    match &runner.rt {
        Some(rt) => rt.handle().clone(),
        None => tokio::runtime::Handle::current(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_id_is_the_first_windows_until_it_closes() {
        let clients = Clients::default();
        assert!(clients.claim("a", 1));
        assert!(clients.claim("a", 1));
        assert!(!clients.claim("a", 2));
        clients.release(1);
        assert!(clients.claim("a", 2));
    }

    /// The documents the app was launched with go to its main window: the
    /// popover and a Quick Look load the same page, and would take them first
    /// (RFC 0052).
    #[tokio::test]
    async fn the_launch_s_documents_go_to_the_main_window_alone() {
        use crate::window::WindowConfig;
        let dir = std::env::temp_dir().join(format!("elyra-docs-main-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("plan.note");
        std::fs::write(&note, "x").unwrap();

        let prepared = crate::App::new()
            .window(WindowConfig::new("main"))
            .opens(["note"])
            .prepare();
        let shell = TestShell::new(prepared)
            .window(WindowConfig::new("main"))
            .window(WindowConfig::new("popover"))
            .window(WindowConfig::new(crate::window::QUICK_LOOK));
        let documents = shell.runner.ctx.get::<crate::documents::Documents>();
        assert_eq!(documents.open(&shell.runner.ctx, [note.clone()]), 1);

        let ask = |label: &'static str| {
            let request = Request::builder()
                .method("POST")
                .uri("elyra://localhost/__documents/initial")
                .header("x-elyra-token", shell.token())
                .body(rmp_serde::to_vec(&()).unwrap())
                .unwrap();
            shell.handle_in(label, request)
        };
        let names = |body: &[u8]| -> Vec<String> {
            let files: Vec<serde_json::Value> = rmp_serde::from_slice(body).unwrap();
            files
                .iter()
                .map(|f| f["name"].as_str().unwrap().to_owned())
                .collect()
        };
        // Asked first by the popover and a Quick Look: they get none, and
        // leave them waiting.
        assert!(names(&ask("popover").await.into_body()).is_empty());
        assert!(names(&ask(crate::window::QUICK_LOOK).await.into_body()).is_empty());
        assert_eq!(names(&ask("main").await.into_body()), ["plan.note"]);
        // Handed out once.
        assert!(names(&ask("main").await.into_body()).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// So does what a notification was about, when its click started the app.
    #[tokio::test]
    async fn a_click_that_started_the_app_goes_to_the_main_window_alone() {
        use crate::window::WindowConfig;
        let prepared = crate::App::new()
            .window(WindowConfig::new("main"))
            .prepare();
        let shell = TestShell::new(prepared)
            .window(WindowConfig::new("main"))
            .window(WindowConfig::new("popover"));
        let ctx = &shell.runner.ctx;
        ctx.get::<crate::notifier::Clicks>()
            .clicked(ctx, "invoice:7".into());
        let ask = |label: &'static str| {
            let request = Request::builder()
                .method("POST")
                .uri("elyra://localhost/__notify/clicked")
                .header("x-elyra-token", shell.token())
                .body(rmp_serde::to_vec(&()).unwrap())
                .unwrap();
            shell.handle_in(label, request)
        };
        let about = |body: &[u8]| rmp_serde::from_slice::<Vec<String>>(body).unwrap();
        assert!(about(&ask("popover").await.into_body()).is_empty());
        assert_eq!(about(&ask("main").await.into_body()), ["invoice:7"]);
        assert!(about(&ask("main").await.into_body()).is_empty());
    }

    #[test]
    fn a_window_keeps_its_newest_ids() {
        let clients = Clients::default();
        for n in 0..CLIENTS_PER_WINDOW {
            assert!(clients.claim(&format!("doc-{n}"), 1));
        }
        // One more: the oldest is let go, the rest stay the window's.
        assert!(clients.claim("doc-new", 1));
        assert!(clients.claim("doc-0", 2));
        assert!(!clients.claim("doc-1", 2));
        assert!(!clients.claim("doc-new", 2));
    }
}
