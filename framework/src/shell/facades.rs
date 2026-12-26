//! The facade routes: `/__store`, `/__cache`, `/__storage`, `/__queue`,
//! `/__window`, `/__sys`, `/__sidecar`, `/__autostart`.
//!
//! Each is a thin MessagePack adapter over a Rust-side service the container
//! already holds — the frontend half of the same `Cache`/`Storage`/`Queue`
//! facades a command uses directly. Access is decided in [`guard`](super::guard)
//! before any of this runs; what remains here is decoding, dispatch, and the two
//! allowlist checks that need the argument itself (`shell.open`, sidecar spawn).

use crate::window::Windows;

use super::protocol::{msgpack_err, msgpack_ok, Body};
use super::Runner;
use http_types::{header, Response, StatusCode};
use std::borrow::Cow;

#[derive(serde::Deserialize)]
struct StoreSet {
    key: String,
    value: serde_json::Value,
}

#[derive(serde::Deserialize)]
struct StoragePut {
    path: String,
    contents: String,
}

#[derive(serde::Deserialize)]
struct QueuePush {
    job: String,
    #[serde(default)]
    payload: serde_json::Value,
}

#[derive(serde::Deserialize)]
struct CachePut {
    key: String,
    value: serde_json::Value,
    /// Time-to-live in seconds; `None` = forever.
    ttl: Option<u64>,
}

#[derive(serde::Deserialize)]
struct CacheIncr {
    key: String,
    #[serde(default)]
    by: Option<i64>,
}

/// `POST /__store/<op>` — the persistent key-value settings store.
pub(super) fn serve_store(runner: &Runner, op: &str, body: Vec<u8>) -> Body {
    let Some(store) = runner.ctx.try_get::<crate::store::Store>() else {
        return msgpack_err("store unavailable".into());
    };
    match op {
        "get" => match rmp_serde::from_slice::<String>(&body) {
            Ok(key) => msgpack_ok(&store.get(&key)),
            Err(e) => msgpack_err(e.to_string()),
        },
        "set" => match rmp_serde::from_slice::<StoreSet>(&body) {
            Ok(arg) => {
                store.set(arg.key, arg.value);
                msgpack_ok(&())
            }
            Err(e) => msgpack_err(e.to_string()),
        },
        "delete" => match rmp_serde::from_slice::<String>(&body) {
            Ok(key) => msgpack_ok(&store.delete(&key)),
            Err(e) => msgpack_err(e.to_string()),
        },
        "all" => msgpack_ok(&store.all()),
        "clear" => {
            store.clear();
            msgpack_ok(&())
        }
        other => msgpack_err(format!("unknown store op: {other}")),
    }
}

/// `POST /__cache/<op>` — the in-process cache facade (needs `CacheProvider`).
pub(super) fn serve_cache(runner: &Runner, op: &str, body: Vec<u8>) -> Body {
    let Some(cache) = runner.ctx.try_get::<crate::cache::Cache>() else {
        return msgpack_err("cache unavailable (add CacheProvider)".into());
    };
    let ttl = |secs: Option<u64>| secs.map(std::time::Duration::from_secs);
    match op {
        "get" => match rmp_serde::from_slice::<String>(&body) {
            Ok(key) => msgpack_ok(&cache.get(&key)),
            Err(e) => msgpack_err(e.to_string()),
        },
        "put" => match rmp_serde::from_slice::<CachePut>(&body) {
            Ok(a) => {
                cache.put(a.key, a.value, ttl(a.ttl));
                msgpack_ok(&())
            }
            Err(e) => msgpack_err(e.to_string()),
        },
        "add" => match rmp_serde::from_slice::<CachePut>(&body) {
            Ok(a) => msgpack_ok(&cache.add(a.key, a.value, ttl(a.ttl))),
            Err(e) => msgpack_err(e.to_string()),
        },
        "has" => match rmp_serde::from_slice::<String>(&body) {
            Ok(key) => msgpack_ok(&cache.has(&key)),
            Err(e) => msgpack_err(e.to_string()),
        },
        "forget" => match rmp_serde::from_slice::<String>(&body) {
            Ok(key) => msgpack_ok(&cache.forget(&key)),
            Err(e) => msgpack_err(e.to_string()),
        },
        "increment" => match rmp_serde::from_slice::<CacheIncr>(&body) {
            Ok(a) => msgpack_ok(&cache.increment(&a.key, a.by.unwrap_or(1))),
            Err(e) => msgpack_err(e.to_string()),
        },
        "decrement" => match rmp_serde::from_slice::<CacheIncr>(&body) {
            Ok(a) => msgpack_ok(&cache.decrement(&a.key, a.by.unwrap_or(1))),
            Err(e) => msgpack_err(e.to_string()),
        },
        "flush" => {
            cache.flush();
            msgpack_ok(&())
        }
        other => msgpack_err(format!("unknown cache op: {other}")),
    }
}

/// `POST /__storage/<op>` — the filesystem storage facade (needs `StorageProvider`).
pub(super) fn serve_storage(runner: &Runner, op: &str, body: Vec<u8>) -> Body {
    let Some(storage) = runner.ctx.try_get::<crate::storage::Storage>() else {
        return msgpack_err("storage unavailable (add StorageProvider)".into());
    };
    let io_err = |e: std::io::Error| msgpack_err(e.to_string());
    match op {
        "put" => match rmp_serde::from_slice::<StoragePut>(&body) {
            Ok(a) => match storage.put_str(&a.path, &a.contents) {
                Ok(()) => msgpack_ok(&()),
                Err(e) => io_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "get" => match rmp_serde::from_slice::<String>(&body) {
            Ok(p) => match storage.get_str(&p) {
                Ok(s) => msgpack_ok(&s),
                Err(e) => io_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "exists" => match rmp_serde::from_slice::<String>(&body) {
            Ok(p) => msgpack_ok(&storage.exists(&p)),
            Err(e) => msgpack_err(e.to_string()),
        },
        "delete" => match rmp_serde::from_slice::<String>(&body) {
            Ok(p) => match storage.delete(&p) {
                Ok(()) => msgpack_ok(&()),
                Err(e) => io_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "size" => match rmp_serde::from_slice::<String>(&body) {
            Ok(p) => match storage.size(&p) {
                Ok(n) => msgpack_ok(&n),
                Err(e) => io_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "url" => match rmp_serde::from_slice::<String>(&body) {
            Ok(p) => match storage.url(&p) {
                Ok(u) => msgpack_ok(&u),
                Err(e) => io_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "files" => match rmp_serde::from_slice::<String>(&body) {
            Ok(p) => match storage.files(&p) {
                Ok(list) => msgpack_ok(&list),
                Err(e) => io_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        other => msgpack_err(format!("unknown storage op: {other}")),
    }
}

/// `POST /__queue/<op>` — enqueue jobs (needs `QueueProvider`; handlers are Rust-side).
pub(super) fn serve_queue(runner: &Runner, op: &str, body: Vec<u8>) -> Body {
    let Some(queue) = runner.ctx.try_get::<crate::queue::Queue>() else {
        return msgpack_err("queue unavailable (add QueueProvider)".into());
    };
    match op {
        // `false` means the queue was full — surface it instead of pretending
        // the job was accepted.
        "push" => match rmp_serde::from_slice::<QueuePush>(&body) {
            Ok(a) => match queue.push(a.job, a.payload) {
                true => msgpack_ok(&true),
                false => msgpack_err("queue is full; job was not enqueued".into()),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        other => msgpack_err(format!("unknown queue op: {other}")),
    }
}

/// `POST /__window/<op>` — window control from the frontend, on the window
/// that asked (RFC 0016). Without one (the test harness), on the focused or
/// primary window.
pub(super) fn serve_window(
    runner: &Runner,
    window: Option<&super::WindowRef>,
    op: &str,
    body: Vec<u8>,
) -> Body {
    use crate::window::WindowAction;
    let Some(windows) = runner.ctx.try_get::<Windows>() else {
        return msgpack_err("window control unavailable".into());
    };
    let action = match op {
        "minimize" => WindowAction::Minimize,
        "toggle_maximize" => WindowAction::ToggleMaximize,
        "toggle_fullscreen" => WindowAction::ToggleFullscreen,
        "close" => WindowAction::Close,
        "focus" => WindowAction::Focus,
        "show" => WindowAction::Show,
        "hide" => WindowAction::Hide,
        "center" => WindowAction::Center,
        // The system's print dialog (RFC 0062): a read-only window may print.
        "print" => WindowAction::Print,
        "set_title" => {
            WindowAction::SetTitle(rmp_serde::from_slice::<String>(&body).unwrap_or_default())
        }
        "set_size" => {
            let (w, h) = rmp_serde::from_slice::<(f64, f64)>(&body).unwrap_or((800.0, 600.0));
            WindowAction::SetSize(w, h)
        }
        // Onto a screen, or elsewhere on this one (RFC 0113).
        "place" => match rmp_serde::from_slice(&body) {
            Ok(placement) => WindowAction::Place(placement),
            Err(e) => return msgpack_err(format!("not a place: {e}")),
        },
        // The app, not a window: as the tray's Quit item (RFC 0020).
        "quit" => return msgpack_ok(&windows.quit()),
        // Quick Look (RFC 0041): one of the app's own routes, beside the
        // window that asked; never a URL.
        "quick-look-show" => {
            let route = rmp_serde::from_slice::<String>(&body).unwrap_or_default();
            let Some(route) = crate::window::quick_look_route(&route) else {
                return msgpack_err(format!("not one of the app's routes: {route}"));
            };
            return msgpack_ok(&windows.quick_look(window.and_then(|w| w.native), Some(route)));
        }
        "quick-look-hide" => return msgpack_ok(&windows.quick_look(None, None)),
        other => return msgpack_err(format!("unknown window op: {other}")),
    };
    let ok = match window.and_then(|w| w.native) {
        Some(native) => windows.command_on(native, action),
        None => windows.command_for(None, action),
    };
    msgpack_ok(&ok)
}

/// `POST /__window/screens` — the screens there are, and where the window
/// that asked is on them (RFC 0113).
pub(super) async fn serve_screens(runner: &Runner, window: Option<&super::WindowRef>) -> Body {
    let Some(windows) = runner.ctx.try_get::<Windows>() else {
        return msgpack_err("window control unavailable".into());
    };
    msgpack_ok(
        &windows
            .ask_screens(window.and_then(|w| w.native), None)
            .await,
    )
}

/// `POST /__window/pdf` — the window's page as a PDF (RFC 0062), on the
/// window that asked. The answer is the PDF itself (`application/pdf`).
pub(super) async fn serve_pdf(
    runner: &Runner,
    window: Option<&super::WindowRef>,
    body: Vec<u8>,
) -> Body {
    use crate::window::{PdfPage, WindowAction};
    let Some(windows) = runner.ctx.try_get::<Windows>() else {
        return msgpack_err("window control unavailable".into());
    };
    let page = if body.is_empty() {
        PdfPage::default()
    } else {
        match rmp_serde::from_slice::<Option<PdfPage>>(&body) {
            Ok(page) => page.unwrap_or_default(),
            Err(e) => return msgpack_err(format!("not a page: {e}")),
        }
    };
    let (reply, answer) = tokio::sync::oneshot::channel();
    let action = WindowAction::Pdf(Box::new(page), reply);
    let sent = match window.and_then(|w| w.native) {
        Some(native) => windows.command_on(native, action),
        None => windows.command_for(None, action),
    };
    if !sent {
        return msgpack_err("the app is ending".into());
    }
    match tokio::time::timeout(std::time::Duration::from_secs(120), answer).await {
        Ok(Ok(Ok(pdf))) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/pdf")
            .header(header::CACHE_CONTROL, "no-store")
            .header("x-elyra-status", "ok")
            .body(Cow::Owned(pdf))
            .unwrap(),
        Ok(Ok(Err(e))) => msgpack_err(e),
        Ok(Err(_)) => msgpack_err("the window is gone, or makes no PDF here".into()),
        Err(_) => msgpack_err("the PDF took too long".into()),
    }
}

/// The page's `notify(title, body, { about })`.
#[cfg(feature = "system")]
#[derive(serde::Deserialize)]
struct Notify {
    title: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    about: Option<String>,
}

/// Dispatch a `/__sys/<op>` native-system call. Args arrive as a MessagePack
/// body; results are MessagePack (errors surface via `x-elyra-status`).
#[cfg(feature = "system")]
pub(super) async fn serve_system(
    policy: &crate::security::Policy,
    ctx: &crate::Ctx,
    op: &str,
    body: Vec<u8>,
) -> Body {
    use crate::files::{ChosenFile, FileChoice};
    use crate::system;
    let notifier = ctx.try_get::<crate::notifier::Notifier>();
    match op {
        // What the user picks is granted for this run (RFC 0009): the
        // frontend gets `ChosenFile`s, never paths a command would trust.
        "dialog.open" => match rmp_serde::from_slice::<system::OpenDialog>(&body) {
            Ok(opt) => {
                let kind = if opt.directory {
                    FileChoice::Folder
                } else {
                    FileChoice::Open
                };
                let chosen: Vec<ChosenFile> = system::open_dialog(opt)
                    .await
                    .into_iter()
                    .map(|path| ChosenFile::grant(path.into(), kind))
                    .collect();
                msgpack_ok(&chosen)
            }
            Err(e) => msgpack_err(e.to_string()),
        },
        "dialog.save" => match rmp_serde::from_slice::<system::SaveDialog>(&body) {
            Ok(opt) => msgpack_ok(
                &system::save_dialog(opt)
                    .await
                    .map(|path| ChosenFile::grant(path.into(), FileChoice::Save)),
            ),
            Err(e) => msgpack_err(e.to_string()),
        },
        "shell.open" => match rmp_serde::from_slice::<String>(&body) {
            // Handing an arbitrary string to the OS default handler is an
            // execute-anything primitive; the policy decides what may pass.
            Ok(target) => match policy.allows_open(&target) {
                Ok(()) => match system::open_external(&target) {
                    Ok(()) => msgpack_ok(&()),
                    Err(e) => msgpack_err(e),
                },
                Err(e) => msgpack_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "clipboard.read" => match system::clipboard_read() {
            Ok(text) => msgpack_ok(&text),
            Err(e) => msgpack_err(e),
        },
        "clipboard.write" => match rmp_serde::from_slice::<String>(&body) {
            Ok(text) => match system::clipboard_write(&text) {
                Ok(()) => msgpack_ok(&()),
                Err(e) => msgpack_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        // The page saves what it made where the user chose (RFC 0060).
        "file.write" => match rmp_serde::from_slice::<system::FileWrite>(&body) {
            Ok(write) => match crate::files::write_saved(&write.id, &write.bytes.0) {
                Ok(path) => msgpack_ok(&path),
                Err(e) => msgpack_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "clipboard.image" => match rmp_serde::from_slice::<system::Bytes>(&body) {
            Ok(png) => match system::clipboard_write_image(&png.0) {
                Ok(()) => msgpack_ok(&()),
                Err(e) => msgpack_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "notify" => match rmp_serde::from_slice::<Notify>(&body) {
            Ok(n) => {
                let notifier = notifier.as_deref().cloned().unwrap_or_default();
                let shown = crate::notifier::Shown {
                    title: n.title,
                    body: n.body,
                };
                let sent = match n.about {
                    Some(about) => notifier.show_about(ctx, shown, about),
                    None => notifier.show(shown, None),
                };
                match sent {
                    Ok(()) => msgpack_ok(&()),
                    Err(e) => msgpack_err(e),
                }
            }
            Err(e) => msgpack_err(e.to_string()),
        },
        "notify.permission" => {
            let notifier = notifier.as_deref().cloned().unwrap_or_default();
            msgpack_ok(&notifier.permission().await)
        }
        "notify.ask" => {
            let notifier = notifier.as_deref().cloned().unwrap_or_default();
            msgpack_ok(&notifier.ask().await)
        }
        "paths" => msgpack_ok(&system::paths()),
        other => msgpack_err(format!("unknown system op: {other}")),
    }
}

#[cfg(feature = "sidecar")]
#[derive(serde::Deserialize)]
struct SidecarSpawn {
    program: String,
    #[serde(default)]
    args: Vec<String>,
}

#[cfg(feature = "sidecar")]
#[derive(serde::Deserialize)]
struct SidecarWrite {
    id: u32,
    data: String,
}

/// `POST /__sidecar/<op>` — spawn / write / kill sidecar processes.
#[cfg(feature = "sidecar")]
pub(super) fn serve_sidecar(runner: &Runner, op: &str, body: Vec<u8>) -> Body {
    let Some(sc) = runner.ctx.try_get::<crate::sidecar::Sidecar>() else {
        return msgpack_err("sidecar unavailable".into());
    };
    match op {
        "spawn" => match rmp_serde::from_slice::<SidecarSpawn>(&body) {
            // Default deny: the frontend may only spawn programs the app named
            // via `App::sidecar_allow`. Rust-side `Sidecar::spawn` is unrestricted.
            Ok(a) => match runner.policy.allows_sidecar(&a.program) {
                Ok(()) => match sc.spawn(&a.program, &a.args) {
                    Ok(id) => msgpack_ok(&id),
                    Err(e) => msgpack_err(e),
                },
                Err(e) => msgpack_err(e),
            },
            Err(e) => msgpack_err(e.to_string()),
        },
        "write" => match rmp_serde::from_slice::<SidecarWrite>(&body) {
            Ok(a) => msgpack_ok(&sc.write(a.id, a.data.into_bytes())),
            Err(e) => msgpack_err(e.to_string()),
        },
        "kill" => match rmp_serde::from_slice::<u32>(&body) {
            Ok(id) => msgpack_ok(&sc.kill(id)),
            Err(e) => msgpack_err(e.to_string()),
        },
        other => msgpack_err(format!("unknown sidecar op: {other}")),
    }
}

/// `POST /__autostart/<op>` — launch-at-login control.
#[cfg(feature = "autostart")]
pub(super) fn serve_autostart(runner: &Runner, op: &str) -> Body {
    let app = &runner.about.name;
    match op {
        "enable" => match crate::autostart::enable(app) {
            Ok(()) => msgpack_ok(&()),
            Err(e) => msgpack_err(e),
        },
        "disable" => match crate::autostart::disable(app) {
            Ok(()) => msgpack_ok(&()),
            Err(e) => msgpack_err(e),
        },
        "status" => match crate::autostart::is_enabled(app) {
            Ok(enabled) => msgpack_ok(&enabled),
            Err(e) => msgpack_err(e),
        },
        other => msgpack_err(format!("unknown autostart op: {other}")),
    }
}

/// The catalog the frontend's `$t(..)` reads: the current locale, the fallback,
/// and every message the locale resolves to (fallback underneath).
#[derive(serde::Serialize)]
struct I18nPayload {
    locale: String,
    fallback: String,
    messages: std::collections::BTreeMap<String, String>,
}

/// `GET /__i18n` — the resolved catalog; `POST /__i18n/locale` — switch locale
/// (a MessagePack string) and return the new catalog. Needs `I18nProvider`.
pub(super) fn serve_i18n(runner: &Runner, op: &str, body: Vec<u8>) -> Body {
    let Some(t) = runner.ctx.try_get::<crate::i18n::Translator>() else {
        return msgpack_err("i18n unavailable (add I18nProvider)".into());
    };
    match op {
        "" => {}
        "locale" => match rmp_serde::from_slice::<String>(&body) {
            Ok(locale) => t.set_locale(&locale),
            Err(e) => return msgpack_err(e.to_string()),
        },
        other => return msgpack_err(format!("unknown i18n op: {other}")),
    }
    msgpack_ok(&I18nPayload {
        locale: t.locale(),
        fallback: t.fallback().to_owned(),
        messages: t.resolved(),
    })
}
