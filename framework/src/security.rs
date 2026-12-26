//! The IPC security policy: origin handling, the per-run IPC token, and the
//! allowlists that gate the dangerous native operations.
//!
//! Everything under `elyra://localhost/__*` is a native capability: commands,
//! the filesystem storage facade, the settings store, the clipboard, sidecar
//! processes, the updater. Any script running in the webview can reach those
//! endpoints, so the shell must decide *who* is allowed to call them — not just
//! *what* the call does.
//!
//! Three mechanisms, all enforced in [`crate::shell`]:
//!
//! 1. **Token** — a random, per-run secret injected into the webview before any
//!    page script runs (`window.__ELYRA__.token`) and required on every `/__*`
//!    request. A page the app never loaded (a remote iframe, an injected
//!    `<script src>` fetching cross-origin) doesn't have it.
//! 2. **Origin** — CORS headers are only emitted for the dev server's exact
//!    origin, and only when `ELYRA_DEV_URL` is set. In a production build there
//!    are no `Access-Control-Allow-*` headers at all, so a foreign origin can't
//!    read a response even if it manages to issue the request.
//! 3. **Allowlists** — `shell.open` accepts only approved URL schemes (and
//!    refuses executable files), and `sidecar` refuses to spawn any program the
//!    app hasn't explicitly allowed.
//! 4. **Abilities** — a command declaring `#[command(can = "posts.delete")]` is
//!    unreachable from the webview until the app grants that ability. The
//!    capability model gates whole *routes*; abilities gate individual commands
//!    inside `/__cmd/*`, which would otherwise be one all-or-nothing grant.
//!
//! See `App::allow_open_schemes` and `App::sidecar_allow` to widen the third,
//! and `App::allow_ability` for the fourth.

/// Where the shell answers the page: `elyra://localhost`, except on Windows,
/// where WebView2 serves a custom protocol as `http://<scheme>.<host>`. The
/// page is told it (`globalThis.__ELYRA__.origin`) and calls the shell there.
#[cfg(target_os = "windows")]
pub(crate) const IPC_ORIGIN: &str = "http://elyra.localhost";
/// See the Windows one.
#[cfg(not(target_os = "windows"))]
pub(crate) const IPC_ORIGIN: &str = "elyra://localhost";

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

/// A native capability the **frontend** can ask the shell for.
///
/// Each `/__*` route maps to one of these (see [`Capability::for_route`]). The
/// everyday ones are granted by default; the destructive or expensive ones are
/// opt-in through `App::allow_frontend`, so a stray script can't wipe a user's
/// settings or trigger a binary replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    /// Invoke `#[command]` handlers (`/__cmd/*`). Individual commands can narrow
    /// this further with `#[command(can = "…")]` — see [`Policy::grants_ability`].
    Commands,
    /// Window control (`/__window/*`).
    Window,
    /// Read/write the settings store (`/__store/{get,set,delete,all}`), and
    /// a list's saved views (`/__views/*`, RFC 0076).
    Store,
    /// Wipe the whole settings store (`/__store/clear`). **Opt-in.**
    StoreClear,
    /// Read/write the cache (`/__cache/*` except `flush`).
    Cache,
    /// Drop the entire cache (`/__cache/flush`). **Opt-in.**
    CacheFlush,
    /// Read from the storage disk (`get` / `exists` / `size` / `url` / `files`).
    StorageRead,
    /// Write to the storage disk (`put`).
    StorageWrite,
    /// Delete files on the storage disk. **Opt-in.**
    StorageDelete,
    /// Enqueue background jobs (`/__queue/push`).
    Queue,
    /// Spawn/write/kill sidecar processes (also program-allowlisted).
    Sidecar,
    /// Native dialogs, clipboard, notifications, paths (`/__sys/*`).
    System,
    /// Launch-at-login control (`/__autostart/*`).
    Autostart,
    /// Check for updates (`/__update/check`).
    Updater,
    /// Download + apply an update and relaunch (`/__update/install`,
    /// `/__update/restart`). **Opt-in.**
    UpdaterInstall,
    /// Sign in to and out of the Laravel backend, and read the state
    /// (`/__auth/*`, RFC 0005). The token itself never reaches the frontend.
    Auth,
    /// Talk to the app's assistant (`/__assistant/*`, RFC 0011): prompt it,
    /// answer its questions, stop it. It reaches only what `App::assistant`
    /// and the user's abilities allow.
    Assistant,
    /// Join and leave Laravel presence channels (`/__presence/*`, RFC 0015):
    /// only those `Backend::presence(..)` lists, and only as Laravel allows;
    /// and tell a joined one the window is editing its record.
    Presence,
    /// Listen to private broadcast channels while the window shows what
    /// they're about (`/__listen/*`, RFC 0023): only those
    /// `Backend::listen(..)` lists, and only as Laravel allows.
    Listen,
    /// Record from the microphone and transcribe what was heard
    /// (`/__mic/*`, RFC 0032). **Opt-in**, through `App::microphone(..)`,
    /// which also says why the app listens.
    Microphone,
    /// Make the diagnostics the user can send, and save them where the user
    /// chooses (`/__diagnostics/*`, RFC 0033). **Opt-in**, through
    /// `App::diagnostics()`.
    Diagnostics,
    /// Read and change the app's own menu items: greyed out, checked,
    /// labelled (`/__menu/*`, RFC 0055). Granted by default: it changes how
    /// the menu looks, and a click still only says an id to the page.
    Menu,
}

impl Capability {
    /// The capability a request path + op requires, or `None` for the routes that
    /// are always available (`/__events`, `/__about`, `/__deeplink/*`, `/__cancel`).
    pub fn for_route(path: &str) -> Option<Capability> {
        // `op` is the last path segment, which distinguishes e.g. a cache read
        // from a cache flush.
        let op = path.rsplit('/').next().unwrap_or_default();
        // A live subscription is a command call that keeps going (RFC 0002).
        if path.starts_with("/__cmd/") || path.starts_with("/__live/") || path == "/__live-stop" {
            return Some(Capability::Commands);
        }
        if path.starts_with("/__window/") {
            return Some(Capability::Window);
        }
        if path.starts_with("/__menu/") {
            return Some(Capability::Menu);
        }
        // A list's saved views (RFC 0076) are the user's settings.
        if path.starts_with("/__views/") {
            return Some(Capability::Store);
        }
        if path.starts_with("/__store/") {
            return Some(match op {
                "clear" => Capability::StoreClear,
                _ => Capability::Store,
            });
        }
        if path.starts_with("/__cache/") {
            return Some(match op {
                "flush" => Capability::CacheFlush,
                _ => Capability::Cache,
            });
        }
        if path.starts_with("/__storage/") {
            return Some(match op {
                "put" => Capability::StorageWrite,
                "delete" => Capability::StorageDelete,
                _ => Capability::StorageRead,
            });
        }
        if path.starts_with("/__queue/") {
            return Some(Capability::Queue);
        }
        if path.starts_with("/__sidecar/") {
            return Some(Capability::Sidecar);
        }
        if path.starts_with("/__sys/") {
            return Some(Capability::System);
        }
        if path.starts_with("/__autostart/") {
            return Some(Capability::Autostart);
        }
        if path.starts_with("/__auth/") {
            return Some(Capability::Auth);
        }
        if path.starts_with("/__assistant/") {
            return Some(Capability::Assistant);
        }
        if path.starts_with("/__presence/") {
            return Some(Capability::Presence);
        }
        if path.starts_with("/__listen/") {
            return Some(Capability::Listen);
        }
        if path.starts_with("/__mic/") {
            return Some(Capability::Microphone);
        }
        if path.starts_with("/__diagnostics/") {
            return Some(Capability::Diagnostics);
        }
        // Restarting into an installed update is as privileged as installing.
        if path == "/__update/install" || path == "/__update/restart" {
            return Some(Capability::UpdaterInstall);
        }
        if path.starts_with("/__update/") {
            return Some(Capability::Updater);
        }
        None
    }

    /// Granted to the frontend unless the app revokes them.
    pub fn defaults() -> &'static [Capability] {
        &[
            Capability::Commands,
            Capability::Window,
            Capability::Store,
            Capability::Cache,
            Capability::StorageRead,
            Capability::StorageWrite,
            Capability::Queue,
            Capability::Sidecar,
            Capability::System,
            Capability::Autostart,
            Capability::Updater,
            Capability::Auth,
            Capability::Assistant,
            Capability::Presence,
            Capability::Listen,
            Capability::Menu,
        ]
    }

    /// How many calls per window this capability tolerates, if it's gated.
    /// Keeps a runaway loop (or a hostile script) from hammering an expensive,
    /// side-effecting operation.
    fn rate_limit(self) -> Option<(u32, Duration)> {
        match self {
            // One install attempt per 10s: it downloads, verifies and relaunches.
            Capability::UpdaterInstall => Some((1, Duration::from_secs(10))),
            Capability::Sidecar => Some((30, Duration::from_secs(60))),
            Capability::Updater => Some((6, Duration::from_secs(60))),
            // Every prompt is a paid model call.
            Capability::Assistant => Some((60, Duration::from_secs(60))),
            // Every transcription is a paid model call too; the server's
            // default allows a user 20 a minute.
            Capability::Microphone => Some((20, Duration::from_secs(60))),
            // Each reads the log, and the outbox from the database.
            Capability::Diagnostics => Some((10, Duration::from_secs(60))),
            _ => None,
        }
    }
}

/// A tiny sliding-window counter for the rate-limited capabilities.
#[derive(Default)]
struct RateGate {
    hits: Mutex<HashMap<Capability, Vec<Instant>>>,
}

impl RateGate {
    /// Record a call, returning `false` when the limit is exceeded.
    fn allow(&self, capability: Capability) -> bool {
        let Some((max, window)) = capability.rate_limit() else {
            return true;
        };
        let mut hits = self.hits.lock();
        let entry = hits.entry(capability).or_default();
        entry.retain(|t| t.elapsed() < window);
        if entry.len() as u32 >= max {
            return false;
        }
        entry.push(Instant::now());
        true
    }
}

/// Whether a call to `path` counts against its capability's rate limit.
fn counted(path: &str) -> bool {
    match path {
        // A restart costs nothing and only follows an install: it doesn't
        // count against the install's one-per-10s.
        "/__update/restart" => false,
        // Only transcribing costs. Stopping and cancelling are never held
        // back: the microphone must always turn off.
        p if p.starts_with("/__mic/") => p == "/__mic/transcribe",
        _ => true,
    }
}

/// URL schemes `shell.open` accepts unless the app widens the list.
const DEFAULT_OPEN_SCHEMES: &[&str] = &["http", "https", "mailto"];

/// Extensions that are executable (or executable-adjacent) on some platform.
/// `shell.open` refuses these outright: "open this file with the OS default
/// handler" must never become "run this program".
const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "exe",
    "bat",
    "cmd",
    "com",
    "msi",
    "msix",
    "scr",
    "ps1",
    "psm1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "lnk",
    "reg",
    "sh",
    "bash",
    "zsh",
    "command",
    "app",
    "scpt",
    "applescript",
    "jar",
    "pkg",
    "dmg",
    "deb",
    "rpm",
    "run",
    "appimage",
    "desktop",
    "so",
    "dylib",
    "dll",
    "py",
    "rb",
    "pl",
    "php",
];

/// The app's IPC security policy. Built by [`crate::App`], held by the shell,
/// and bound in the container so commands can consult it.
#[derive(Clone)]
pub struct Policy {
    /// Random per-run secret required on every `/__*` request.
    token: String,
    /// The dev server's origin (from `ELYRA_DEV_URL`), if we're running under
    /// `rata dev`. `None` in a production build — and then no CORS at all.
    dev_origin: Option<String>,
    /// Extra URL schemes `shell.open` may hand to the OS.
    open_schemes: Vec<String>,
    /// Whether `shell.open` may open local paths (non-executable ones).
    open_paths: bool,
    /// Programs the frontend is allowed to spawn as sidecars.
    sidecar_allow: Vec<String>,
    /// Native capabilities the frontend is granted.
    capabilities: HashSet<Capability>,
    /// Per-command abilities the frontend is granted (`#[command(can = "…")]`).
    /// An entry may end in `*` to cover a namespace.
    abilities: Vec<String>,
    /// Sliding-window limiter for the expensive capabilities.
    rate_gate: Arc<RateGate>,
    /// Maximum accepted request body, in bytes.
    max_body: usize,
    /// Abilities the inspector turned off (RFC 0014); empty in a release.
    mask: crate::inspector::Mask,
    /// `App::codegen_bigint()` (RFC 0045): the page decodes 64-bit integers as
    /// `bigint`, and is told so with its token.
    bigint: bool,
}

impl Policy {
    /// Build the policy for this run: a fresh token, plus the app's allowlists.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        open_schemes: Vec<String>,
        open_paths: bool,
        sidecar_allow: Vec<String>,
        capabilities: HashSet<Capability>,
        abilities: Vec<String>,
        max_body: usize,
        mask: crate::inspector::Mask,
    ) -> Self {
        Self {
            token: random_token(),
            dev_origin: dev_origin(),
            open_schemes,
            open_paths,
            sidecar_allow,
            capabilities,
            abilities,
            rate_gate: Arc::new(RateGate::default()),
            max_body,
            mask,
            bigint: false,
        }
    }

    /// The page decodes 64-bit integers as `bigint` (RFC 0045).
    pub(crate) fn with_bigint(mut self, bigint: bool) -> Self {
        self.bigint = bigint;
        self
    }

    /// Whether the frontend may use `capability`.
    pub fn grants(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }

    /// Check a request path against the capability set + rate limits.
    ///
    /// `Ok(())` for the always-available routes and for granted capabilities that
    /// are under their limit; `Err(reason)` otherwise.
    pub fn allows_route(&self, path: &str) -> Result<(), RouteDenied> {
        let Some(capability) = Capability::for_route(path) else {
            return Ok(());
        };
        if !self.grants(capability) {
            return Err(RouteDenied::NotGranted(capability));
        }
        if counted(path) && !self.rate_gate.allow(capability) {
            return Err(RouteDenied::RateLimited(capability));
        }
        Ok(())
    }

    /// Whether the frontend was granted `ability`, as declared by
    /// `#[command(can = "…")]`.
    ///
    /// **Deny by default.** `Capability::Commands` opens `/__cmd/*` as a whole,
    /// so a single XSS reaches every command an app registers; declaring an
    /// ability takes that command back out of the blanket grant until the app
    /// names it. Grants may end in `*` to cover a namespace (`posts.*`), and a
    /// bare `*` grants every ability.
    ///
    /// Rust-side dispatch is not affected: this gates the webview, the way
    /// [`allows_sidecar`](Self::allows_sidecar) gates frontend sidecar spawn
    /// while `Sidecar::spawn` stays open.
    pub fn grants_ability(&self, ability: &str) -> bool {
        self.abilities
            .iter()
            .any(|granted| ability_matches(granted, ability))
    }

    /// The abilities the inspector turned off (RFC 0014).
    pub fn mask(&self) -> &crate::inspector::Mask {
        &self.mask
    }

    /// The abilities the app grants the frontend, as given. For the
    /// inspector's list.
    #[cfg(debug_assertions)]
    pub(crate) fn granted(&self) -> &[String] {
        &self.abilities
    }

    /// The maximum request body this app accepts on `/__*`.
    pub fn max_body(&self) -> usize {
        self.max_body
    }

    /// A policy for tests: known token, no dev origin, nothing allowed.
    #[cfg(test)]
    pub(crate) fn test_policy() -> Self {
        Self {
            token: "test-token".into(),
            dev_origin: None,
            open_schemes: Vec::new(),
            open_paths: true,
            sidecar_allow: Vec::new(),
            capabilities: Capability::defaults().iter().copied().collect(),
            abilities: Vec::new(),
            rate_gate: Arc::new(RateGate::default()),
            max_body: crate::wire::DEFAULT_MAX_BODY,
            mask: crate::inspector::Mask::default(),
            bigint: false,
        }
    }

    /// A test policy with the given abilities granted.
    #[cfg(test)]
    pub(crate) fn test_policy_granting(abilities: &[&str]) -> Self {
        Self {
            abilities: abilities.iter().map(|a| (*a).to_owned()).collect(),
            ..Self::test_policy()
        }
    }

    /// A test policy that behaves as if `ELYRA_DEV_URL` were set.
    #[cfg(test)]
    pub(crate) fn test_policy_with_dev_origin(origin: &str) -> Self {
        Self {
            dev_origin: Some(origin.to_owned()),
            ..Self::test_policy()
        }
    }

    /// The per-run IPC token.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The dev-server origin CORS is allowed for, if any.
    pub fn dev_origin(&self) -> Option<&str> {
        self.dev_origin.as_deref()
    }

    /// Whether `token` matches this run's token (length-independent compare, so
    /// a wrong-length guess costs the same as a wrong-value one).
    pub fn token_matches(&self, token: Option<&str>) -> bool {
        let Some(token) = token else {
            return false;
        };
        constant_time_eq(token.as_bytes(), self.token.as_bytes())
    }

    /// The JS injected before any page script, handing the frontend its token.
    /// Runs in every frame the webview creates, which is fine: the token only
    /// unlocks what the policy already allows.
    pub(crate) fn init_script(&self) -> String {
        // The token is a hex string and the origin a constant, so neither can
        // break out of its literal.
        let bigint = if self.bigint { ", bigint: true" } else { "" };
        // A debug build says which release the shell is, so the page's
        // runtime can say when it's another (RFC 0057).
        let version = if cfg!(debug_assertions) {
            format!(", version: \"{}\"", env!("CARGO_PKG_VERSION"))
        } else {
            String::new()
        };
        format!(
            "globalThis.__ELYRA__ = Object.freeze({{ token: \"{}\", origin: \"{}\"{bigint}{version} }});",
            self.token, IPC_ORIGIN
        )
    }

    /// Whether a webview may navigate to `url`: the app's own origin, the
    /// dev server's under `rata dev`, and `about:blank`. Anything else (a
    /// link to a website, a script setting `location`) would load a page
    /// that gets this run's IPC token, so it stays out of the webview;
    /// [`crate::shell`] offers it to the OS instead.
    pub fn allows_navigation(&self, url: &str) -> bool {
        self.allows_navigation_on(url, cfg!(target_os = "windows"))
    }

    /// [`allows_navigation`](Self::allows_navigation) as on Windows
    /// (`windows`) or elsewhere, so both are tested on every platform.
    fn allows_navigation_on(&self, url: &str, windows: bool) -> bool {
        let url = url.trim();
        if url == "about:blank" || url == "about:srcdoc" {
            return true;
        }
        let Some(origin) = origin_of(url) else {
            return false;
        };
        // WebView2 can't load a custom scheme: wry serves `elyra://localhost`
        // as `http://elyra.localhost` there and navigates to it, so that
        // exact origin is the app's own on Windows (and only there). It may
        // still report the `elyra://` URL it was given before translating it.
        origin == "elyra://localhost"
            || (windows && origin == "http://elyra.localhost")
            || self.dev_origin.as_deref() == Some(origin.as_str())
    }

    /// Whether `shell.open` may hand `target` to the OS.
    ///
    /// Accepts approved URL schemes, and (when enabled) local paths that exist
    /// and aren't executables. Everything else is refused.
    pub fn allows_open(&self, target: &str) -> Result<(), String> {
        let target = target.trim();
        if target.is_empty() {
            return Err("shell.open: empty target".into());
        }

        if let Some(scheme) = url_scheme(target) {
            let allowed = DEFAULT_OPEN_SCHEMES.contains(&scheme.as_str())
                || self.open_schemes.iter().any(|s| s == &scheme);
            if !allowed {
                return Err(format!(
                    "shell.open: scheme `{scheme}` is not allowed by policy \
                     (add it with App::allow_open_schemes)"
                ));
            }
            if scheme == "file" {
                return Err("shell.open: `file:` URLs are not allowed; pass a path instead".into());
            }
            return Ok(());
        }

        if !self.open_paths {
            return Err("shell.open: opening local paths is disabled by policy".into());
        }
        let path = Path::new(target);
        if !path.is_absolute() {
            return Err("shell.open: only absolute paths are allowed".into());
        }
        if is_executable_path(path) {
            return Err("shell.open: refusing to open an executable file".into());
        }
        if !path.exists() {
            return Err("shell.open: no such file or directory".into());
        }
        Ok(())
    }

    /// Whether the **frontend** may spawn `program` as a sidecar. Default deny:
    /// an app must name the programs it ships with.
    pub fn allows_sidecar(&self, program: &str) -> Result<(), String> {
        if self.sidecar_allow.is_empty() {
            return Err("sidecar: no programs are allowed for frontend spawn \
                 (allow one with App::sidecar_allow)"
                .into());
        }
        let requested = Path::new(program);
        let requested_name = requested.file_name().and_then(|n| n.to_str());
        let allowed = self.sidecar_allow.iter().any(|entry| {
            if entry == program {
                return true;
            }
            // An allowlist entry may be a bare program name; match it against the
            // requested file name so `/usr/bin/ffmpeg` matches `ffmpeg`.
            match (
                Path::new(entry).file_name().and_then(|n| n.to_str()),
                requested_name,
            ) {
                (Some(a), Some(b)) => a == b && !entry.contains('/') && !entry.contains('\\'),
                _ => false,
            }
        });
        if allowed {
            Ok(())
        } else {
            Err(format!(
                "sidecar: `{program}` is not in the allowlist \
                 (allow it with App::sidecar_allow)"
            ))
        }
    }
}

/// Why a `/__*` route was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteDenied {
    /// The app hasn't granted this capability to the frontend.
    NotGranted(Capability),
    /// Granted, but called too often.
    RateLimited(Capability),
}

impl std::fmt::Display for RouteDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RouteDenied::NotGranted(c) => write!(
                f,
                "capability {c:?} is not granted to the frontend \
                 (grant it with App::allow_frontend)"
            ),
            RouteDenied::RateLimited(c) => {
                write!(
                    f,
                    "capability {c:?} was called too often; try again shortly"
                )
            }
        }
    }
}

/// What one window may use, narrowed from the app's grant (RFC 0016): fewer
/// capabilities, fewer abilities, never more. Built from a
/// [`WindowConfig`](crate::window::WindowConfig) (`.deny(..)`,
/// `.only_abilities(..)`, …); the default narrows nothing, so a window
/// without limits has exactly the app's grant.
///
/// The shell knows which window a request comes from by the window's own
/// protocol handler, not by anything the page sends, so a page can't claim
/// another window's limits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowScope {
    /// `Some`: only these capabilities (of those the app grants).
    only_capabilities: Option<HashSet<Capability>>,
    denied: HashSet<Capability>,
    /// `Some`: only abilities these patterns cover.
    only_abilities: Option<Vec<String>>,
    denied_abilities: Vec<String>,
    /// `.read_only()` (RFC 0041): only live commands, under the live write
    /// guard, and only the routes that read.
    read_only: bool,
}

/// A window's ability limits, as the runtime's `can` applies them.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct WindowAbilities {
    /// Only abilities these cover; left out when the window has no such limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only: Option<Vec<String>>,
    /// Abilities these cover are refused in this window.
    pub deny: Vec<String>,
}

impl WindowScope {
    /// Refuse `capability` in this window.
    pub(crate) fn deny(&mut self, capability: Capability) {
        self.denied.insert(capability);
    }

    /// Allow only `capabilities` (of those the app grants); a second call
    /// adds to them.
    pub(crate) fn only_capabilities(&mut self, capabilities: impl IntoIterator<Item = Capability>) {
        self.only_capabilities
            .get_or_insert_with(HashSet::new)
            .extend(capabilities);
    }

    /// Allow only abilities `patterns` cover (`invoices.view`,
    /// `customers.*`); a second call adds to them.
    pub(crate) fn only_abilities<S: Into<String>>(
        &mut self,
        patterns: impl IntoIterator<Item = S>,
    ) {
        self.only_abilities
            .get_or_insert_with(Vec::new)
            .extend(patterns.into_iter().map(Into::into));
    }

    /// Refuse abilities `patterns` cover.
    pub(crate) fn deny_abilities<S: Into<String>>(
        &mut self,
        patterns: impl IntoIterator<Item = S>,
    ) {
        self.denied_abilities
            .extend(patterns.into_iter().map(Into::into));
    }

    /// Only read in this window (RFC 0041).
    pub(crate) fn read_only(&mut self) {
        self.read_only = true;
    }

    /// Whether this window only reads.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Whether the window narrows nothing.
    pub fn is_unlimited(&self) -> bool {
        *self == Self::default()
    }

    /// Whether this window may use `capability`, as far as its own limits go
    /// (the app must grant it too).
    pub fn allows(&self, capability: Capability) -> bool {
        !(self.read_only && WRITES.contains(&capability))
            && !self.denied.contains(&capability)
            && self
                .only_capabilities
                .as_ref()
                .is_none_or(|only| only.contains(&capability))
    }

    /// Whether this window may use `ability`, as far as its own limits go
    /// (the app must grant it, and the user hold it, too).
    pub fn allows_ability(&self, ability: &str) -> bool {
        !self
            .denied_abilities
            .iter()
            .any(|denied| ability_matches(denied, ability))
            && self
                .only_abilities
                .as_ref()
                .is_none_or(|only| only.iter().any(|p| ability_matches(p, ability)))
    }

    /// The ability limits, for the runtime's `can`; `None` when there are
    /// none.
    pub fn abilities(&self) -> Option<WindowAbilities> {
        (self.only_abilities.is_some() || !self.denied_abilities.is_empty()).then(|| {
            WindowAbilities {
                only: self.only_abilities.clone(),
                deny: self.denied_abilities.clone(),
            }
        })
    }

    /// The capabilities the app grants that this window doesn't, by name, for
    /// the inspector.
    #[cfg(debug_assertions)]
    pub(crate) fn denied_of(&self, policy: &Policy) -> Vec<String> {
        let mut names: Vec<String> = policy
            .capabilities
            .iter()
            .filter(|c| !self.allows(**c))
            .map(|c| format!("{c:?}"))
            .collect();
        names.sort();
        names
    }
}

/// What a read-only window (RFC 0041) never has: each only changes
/// something.
const WRITES: &[Capability] = &[
    Capability::StoreClear,
    Capability::CacheFlush,
    Capability::StorageWrite,
    Capability::StorageDelete,
    Capability::Queue,
    Capability::Sidecar,
    Capability::Autostart,
    Capability::UpdaterInstall,
    Capability::Microphone,
    Capability::Diagnostics,
];

/// Whether a read-only window (RFC 0041) may call `path`: the routes that
/// read, and the live commands (checked by name in the guard). Anything
/// that changes something, the store's `set`, the clipboard, a dialog, a
/// sign-out, the assistant's key, the app's locale, what presence says to
/// others, isn't on the list.
pub(crate) fn read_only_allows(path: &str) -> bool {
    let op = path.rsplit('/').next().unwrap_or_default();
    let under = |prefix: &str| path.starts_with(prefix);
    if under("/__cmd/") || under("/__live/") || path == "/__live-stop" {
        return true;
    }
    if under("/__window/") {
        return op != "quit";
    }
    // A window that only reads may read the menu, not change it (RFC 0055).
    if under("/__menu/") {
        return op == "state";
    }
    if under("/__store/") {
        return matches!(op, "get" | "all");
    }
    if under("/__views/") {
        return op == "list";
    }
    if under("/__cache/") {
        return matches!(op, "get" | "has");
    }
    if under("/__storage/") {
        return matches!(op, "get" | "exists" | "size" | "url" | "files");
    }
    if under("/__sys/") {
        return op == "paths";
    }
    if under("/__update/") {
        return op == "check";
    }
    if under("/__auth/") {
        return matches!(
            op,
            "state"
                | "accounts"
                | "broadcasting"
                | "abilities"
                | "connection"
                | "outbox"
                | "transfers"
                | "notifications"
                | "pending"
                | "editing"
        );
    }
    // The window's own conversation; not the key in the keychain.
    if under("/__assistant/") {
        return matches!(
            op,
            "prompt"
                | "selected"
                | "confirm"
                | "stop"
                | "reset"
                | "tools"
                | "prompts"
                | "source"
                | "complete"
        );
    }
    // Who's there, and listening: nothing said to them (editing, following,
    // a route).
    if under("/__presence/") || under("/__listen/") {
        return matches!(op, "join" | "leave");
    }
    // The routes no capability guards, one by one: the locale is the whole
    // app's, so only read here. A call cancelled is the window's own.
    matches!(
        path,
        "/__events" | "/__about" | "/__deeplink/initial" | "/__page-error" | "/__cancel"
    ) || path == "/__i18n"
        || path == "/__i18n/"
        || under("/__inspector/")
}

/// The default Content-Security-Policy served with HTML responses.
///
/// Local-app shaped: only our own origin may supply code, inline styles are
/// allowed (component frameworks inject them), `data:`/`blob:` images are fine,
/// and plugins/embedding are off. Override with `App::csp`, or turn it off
/// entirely with `App::csp_disabled`.
pub const DEFAULT_CSP: &str = "default-src 'self' elyra:; \
     script-src 'self' elyra:; \
     style-src 'self' elyra: 'unsafe-inline'; \
     img-src 'self' elyra: data: blob:; \
     font-src 'self' elyra: data:; \
     media-src 'self' elyra: blob:; \
     connect-src 'self' elyra:; \
     object-src 'none'; \
     base-uri 'none'; \
     frame-ancestors 'none'";

/// The dev server's URL (`ELYRA_DEV_URL`, set by `rata dev`): **debug
/// builds only**. A release build ignores it, so no environment variable
/// can make an installed app load another page and hand it the IPC token.
pub(crate) fn dev_url() -> Option<String> {
    dev_url_in(cfg!(debug_assertions), std::env::var("ELYRA_DEV_URL").ok())
}

/// [`dev_url`], for a build that is (`debug`) or isn't a debug build.
fn dev_url_in(debug: bool, set: Option<String>) -> Option<String> {
    let url = set?.trim().to_owned();
    if url.is_empty() {
        return None;
    }
    if debug {
        return Some(url);
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        eprintln!("elyra: ELYRA_DEV_URL is ignored in a release build; the app loads its own page")
    });
    None
}

/// The dev server's origin, when running under `rata dev` (a debug build).
fn dev_origin() -> Option<String> {
    origin_of(&dev_url()?)
}

/// `scheme://host[:port]` of `url`, lowercased, without path, query or
/// user info: what an origin is compared as. `None` when it has no host.
fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    // `user:pass@host` is not the host.
    let host = authority.rsplit('@').next()?;
    if scheme.is_empty() || host.is_empty() {
        return None;
    }
    Some(format!(
        "{}://{}",
        scheme.to_ascii_lowercase(),
        host.to_ascii_lowercase()
    ))
}

/// The scheme of `target` if it looks like a URL (`scheme://…` or `mailto:…`),
/// lowercased. Windows drive letters (`C:\…`) are not schemes.
fn url_scheme(target: &str) -> Option<String> {
    let (scheme, rest) = target.split_once(':')?;
    if scheme.len() < 2 || rest.is_empty() {
        return None; // `C:\path` — a Windows path, not a URL
    }
    if !scheme
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.')
    {
        return None;
    }
    if !scheme.chars().next()?.is_ascii_alphabetic() {
        return None;
    }
    Some(scheme.to_ascii_lowercase())
}

/// Whether the path's extension is executable on any supported platform.
pub(crate) fn is_executable_path(path: &Path) -> bool {
    // `.app` and `.appimage` are directories/bundles, so check every component:
    // `/Applications/Evil.app/Contents/MacOS/evil` must not slip through.
    path.components().any(|c| {
        Path::new(c.as_os_str())
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| EXECUTABLE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false)
    })
}

/// Compare two byte strings without an early return on the first difference.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = (a.len() ^ b.len()) as u8;
    let n = a.len().min(b.len());
    for i in 0..n {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// A 256-bit random hex token, shared with the single-instance handshake.
pub(crate) fn random_hex_token() -> String {
    random_token()
}

/// Whether a grant covers `ability`: an exact name, or a `*`-suffixed
/// namespace (`posts.*` covers `posts.delete`). Shared by the frontend's grant
/// and an MCP agent's.
/// What the signed-in user may do, when the app knows it (RFC 0010): a
/// `can` command needs the app's grant *and* this.
/// Whether the page's user may use `ability`, as a command that takes it
/// would be let through (RFC 0090): the app grants it to the frontend, the
/// inspector hasn't turned it off, and, with a Laravel backend's abilities,
/// the signed-in user has it. For a command that serves several abilities'
/// data at once, such as the app's activity over every model it may view.
pub fn may(ctx: &crate::Ctx, ability: &str) -> bool {
    if let Some(policy) = ctx.try_get::<Policy>() {
        if crate::inspector::masked(Some(policy.mask()), ability).is_some()
            || !policy.grants_ability(ability)
        {
            return false;
        }
    }
    #[cfg(feature = "backend")]
    if let Some(abilities) = ctx.try_get::<crate::abilities::Abilities>() {
        return abilities.allows(ability);
    }
    true
}

pub(crate) trait UserAbilities: Send + Sync {
    fn user_allows(&self, ability: &str) -> bool;
}

pub(crate) fn ability_matches(granted: &str, ability: &str) -> bool {
    match granted.strip_suffix('*') {
        Some(prefix) => ability.starts_with(prefix),
        None => granted == ability,
    }
}

/// A 256-bit random hex token.
///
/// Uses `RandomState`, whose keys come from OS entropy (the same source
/// `HashMap` relies on for HashDoS resistance) — no extra dependency, and the
/// value only has to be unguessable for the lifetime of this process.
pub(crate) fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let mut token = String::with_capacity(64);
    for round in 0..4u64 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(round);
        hasher.write_u64(std::process::id() as u64);
        hasher.write_u64(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(round),
        );
        token.push_str(&format!("{:016x}", hasher.finish()));
    }
    token
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page learns its token and where to call the shell, before its
    /// own scripts: `elyra://localhost`, or `http://elyra.localhost` on
    /// Windows, where WebView2 serves a custom protocol that way.
    #[test]
    fn the_init_script_gives_the_page_its_token_and_origin() {
        let script = Policy::test_policy().init_script();
        assert_eq!(
            script,
            format!(
                "globalThis.__ELYRA__ = Object.freeze({{ token: \"test-token\", origin: \"{IPC_ORIGIN}\", version: \"{}\" }});",
                env!("CARGO_PKG_VERSION")
            )
        );
        if cfg!(target_os = "windows") {
            assert_eq!(IPC_ORIGIN, "http://elyra.localhost");
        } else {
            assert_eq!(IPC_ORIGIN, "elyra://localhost");
        }
    }

    fn policy() -> Policy {
        Policy {
            open_schemes: vec!["slack".into()],
            sidecar_allow: vec!["ffmpeg".into(), "/opt/tools/helper".into()],
            ..Policy::test_policy()
        }
    }

    #[test]
    fn a_window_without_limits_narrows_nothing() {
        let scope = WindowScope::default();
        assert!(scope.is_unlimited());
        assert!(Capability::defaults().iter().all(|c| scope.allows(*c)));
        assert!(scope.allows_ability("invoices.delete"));
        assert_eq!(scope.abilities(), None);
    }

    #[test]
    fn a_window_denies_a_capability() {
        let mut scope = WindowScope::default();
        scope.deny(Capability::Assistant);
        assert!(!scope.is_unlimited());
        assert!(!scope.allows(Capability::Assistant));
        assert!(scope.allows(Capability::Commands));
        // Capabilities don't touch abilities.
        assert_eq!(scope.abilities(), None);
    }

    #[test]
    fn only_capabilities_keeps_those_and_adds_on_a_second_call() {
        let mut scope = WindowScope::default();
        scope.only_capabilities([Capability::Commands]);
        assert!(scope.allows(Capability::Commands));
        assert!(!scope.allows(Capability::Window));
        scope.only_capabilities([Capability::Window]);
        assert!(scope.allows(Capability::Window));
        // A denial wins over `only`.
        scope.deny(Capability::Window);
        assert!(!scope.allows(Capability::Window));
    }

    #[test]
    fn only_abilities_and_deny_abilities_use_the_grant_patterns() {
        let mut scope = WindowScope::default();
        scope.only_abilities(["invoices.*", "customers.view"]);
        assert!(scope.allows_ability("invoices.view"));
        assert!(scope.allows_ability("invoices.delete"));
        assert!(scope.allows_ability("customers.view"));
        assert!(!scope.allows_ability("customers.delete"));
        scope.deny_abilities(["invoices.delete"]);
        assert!(!scope.allows_ability("invoices.delete"));
        assert!(scope.allows_ability("invoices.view"));
        assert_eq!(
            scope.abilities(),
            Some(WindowAbilities {
                only: Some(vec!["invoices.*".into(), "customers.view".into()]),
                deny: vec!["invoices.delete".into()],
            })
        );
    }

    #[test]
    fn deny_abilities_alone_leaves_the_rest() {
        let mut scope = WindowScope::default();
        scope.deny_abilities(["billing.*"]);
        assert!(!scope.allows_ability("billing.refund"));
        assert!(scope.allows_ability("customers.delete"));
        let limits = scope.abilities().unwrap();
        assert_eq!(limits.only, None);
        assert_eq!(limits.deny, ["billing.*"]);
    }

    #[test]
    fn routes_map_to_capabilities() {
        assert_eq!(
            Capability::for_route("/__cmd/greet"),
            Some(Capability::Commands)
        );
        assert_eq!(
            Capability::for_route("/__store/set"),
            Some(Capability::Store)
        );
        assert_eq!(
            Capability::for_route("/__store/clear"),
            Some(Capability::StoreClear)
        );
        assert_eq!(
            Capability::for_route("/__cache/get"),
            Some(Capability::Cache)
        );
        assert_eq!(
            Capability::for_route("/__cache/flush"),
            Some(Capability::CacheFlush)
        );
        assert_eq!(
            Capability::for_route("/__storage/get"),
            Some(Capability::StorageRead)
        );
        assert_eq!(
            Capability::for_route("/__storage/put"),
            Some(Capability::StorageWrite)
        );
        assert_eq!(
            Capability::for_route("/__storage/delete"),
            Some(Capability::StorageDelete)
        );
        assert_eq!(
            Capability::for_route("/__update/check"),
            Some(Capability::Updater)
        );
        assert_eq!(
            Capability::for_route("/__update/install"),
            Some(Capability::UpdaterInstall)
        );
        // Always-available routes need no capability.
        assert_eq!(Capability::for_route("/__events"), None);
        assert_eq!(Capability::for_route("/__about"), None);
        assert_eq!(Capability::for_route("/__cancel"), None);
        assert_eq!(Capability::for_route("/__deeplink/initial"), None);
        assert_eq!(Capability::for_route("/__documents/initial"), None);
    }

    #[test]
    fn destructive_capabilities_are_opt_in() {
        let p = policy();
        assert!(p.allows_route("/__store/set").is_ok());
        assert!(p.allows_route("/__cache/get").is_ok());
        assert!(p.allows_route("/__storage/put").is_ok());
        assert!(p.allows_route("/__events").is_ok());

        assert_eq!(
            p.allows_route("/__store/clear"),
            Err(RouteDenied::NotGranted(Capability::StoreClear))
        );
        assert_eq!(
            p.allows_route("/__cache/flush"),
            Err(RouteDenied::NotGranted(Capability::CacheFlush))
        );
        assert_eq!(
            p.allows_route("/__storage/delete"),
            Err(RouteDenied::NotGranted(Capability::StorageDelete))
        );
        assert_eq!(
            p.allows_route("/__update/install"),
            Err(RouteDenied::NotGranted(Capability::UpdaterInstall))
        );
        assert_eq!(
            p.allows_route("/__update/restart"),
            Err(RouteDenied::NotGranted(Capability::UpdaterInstall))
        );
    }

    #[test]
    fn the_microphone_is_opt_in() {
        for route in [
            "/__mic/start",
            "/__mic/stop",
            "/__mic/cancel",
            "/__mic/transcribe",
        ] {
            assert_eq!(Capability::for_route(route), Some(Capability::Microphone));
        }
        assert!(!Capability::defaults().contains(&Capability::Microphone));
        let mut p = policy();
        assert_eq!(
            p.allows_route("/__mic/start"),
            Err(RouteDenied::NotGranted(Capability::Microphone))
        );
        p.capabilities.insert(Capability::Microphone);
        assert!(p.allows_route("/__mic/start").is_ok());
    }

    #[test]
    fn granting_a_capability_opens_the_route() {
        let mut p = policy();
        p.capabilities.insert(Capability::StoreClear);
        assert!(p.allows_route("/__store/clear").is_ok());
    }

    #[test]
    fn expensive_capabilities_are_rate_limited() {
        let mut p = policy();
        p.capabilities.insert(Capability::UpdaterInstall);
        assert!(p.allows_route("/__update/install").is_ok());
        // One install per 10s — the second attempt is throttled, not denied.
        assert_eq!(
            p.allows_route("/__update/install"),
            Err(RouteDenied::RateLimited(Capability::UpdaterInstall))
        );
        // An unrelated route is unaffected.
        assert!(p.allows_route("/__store/set").is_ok());
        // The restart that follows an install isn't throttled by it.
        assert!(p.allows_route("/__update/restart").is_ok());
    }

    #[test]
    fn only_transcribing_counts_against_the_microphones_limit() {
        let mut p = policy();
        p.capabilities.insert(Capability::Microphone);
        for _ in 0..20 {
            assert!(p.allows_route("/__mic/transcribe").is_ok());
        }
        assert_eq!(
            p.allows_route("/__mic/transcribe"),
            Err(RouteDenied::RateLimited(Capability::Microphone))
        );
        // The microphone still starts, and always stops.
        for _ in 0..50 {
            assert!(p.allows_route("/__mic/start").is_ok());
            assert!(p.allows_route("/__mic/stop").is_ok());
            assert!(p.allows_route("/__mic/cancel").is_ok());
        }
    }

    #[test]
    fn tokens_are_random_and_long() {
        let a = random_token();
        let b = random_token();
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn token_must_match_exactly() {
        let p = policy();
        assert!(p.token_matches(Some("test-token")));
        assert!(!p.token_matches(Some("test-tokeN")));
        assert!(!p.token_matches(Some("test-toke")));
        assert!(!p.token_matches(Some("")));
        assert!(!p.token_matches(None));
    }

    #[test]
    fn open_allows_web_schemes_and_extra_schemes() {
        let p = policy();
        assert!(p.allows_open("https://example.com").is_ok());
        assert!(p.allows_open("http://localhost:5173").is_ok());
        assert!(p.allows_open("mailto:a@b.c").is_ok());
        assert!(p.allows_open("slack://channel?id=1").is_ok());
    }

    #[test]
    fn open_rejects_unapproved_schemes_and_executables() {
        let p = policy();
        assert!(p.allows_open("smb://share/x").is_err());
        assert!(p.allows_open("javascript:alert(1)").is_err());
        assert!(p.allows_open("file:///etc/passwd").is_err());
        assert!(p.allows_open("").is_err());
        // Executables, by extension anywhere in the path.
        assert!(p.allows_open("/Applications/Evil.app").is_err());
        assert!(p
            .allows_open("/Applications/Evil.app/Contents/MacOS/evil")
            .is_err());
        assert!(p.allows_open("/tmp/payload.sh").is_err());
        assert!(p.allows_open("C:\\Windows\\System32\\cmd.exe").is_err());
        // Relative paths are refused even when they exist.
        assert!(p.allows_open("Cargo.toml").is_err());
        // A non-existent (but otherwise fine) path is refused too.
        assert!(p.allows_open("/definitely/not/here.pdf").is_err());
    }

    #[test]
    fn open_allows_an_existing_harmless_file() {
        let p = policy();
        let file = std::env::temp_dir().join("elyra-policy-open-test.txt");
        std::fs::write(&file, b"x").unwrap();
        assert!(p.allows_open(&file.display().to_string()).is_ok());
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn open_paths_can_be_disabled() {
        let mut p = policy();
        p.open_paths = false;
        assert!(p.allows_open("/tmp").is_err());
        assert!(p.allows_open("https://example.com").is_ok());
    }

    #[test]
    fn sidecar_defaults_to_deny() {
        let mut p = policy();
        p.sidecar_allow.clear();
        assert!(p.allows_sidecar("ffmpeg").is_err());
        assert!(p.allows_sidecar("/bin/sh").is_err());
    }

    #[test]
    fn sidecar_matches_names_and_exact_paths() {
        let p = policy();
        assert!(p.allows_sidecar("ffmpeg").is_ok());
        assert!(p.allows_sidecar("/usr/local/bin/ffmpeg").is_ok());
        assert!(p.allows_sidecar("/opt/tools/helper").is_ok());
        // An allowlist entry given as a path must match exactly.
        assert!(p.allows_sidecar("/tmp/helper").is_err());
        assert!(p.allows_sidecar("bash").is_err());
        assert!(p.allows_sidecar("/bin/sh").is_err());
    }

    #[test]
    fn dev_origin_is_scheme_and_host_only() {
        std::env::set_var("ELYRA_DEV_URL", "http://localhost:5173/some/path");
        assert_eq!(dev_origin().as_deref(), Some("http://localhost:5173"));
        std::env::remove_var("ELYRA_DEV_URL");
        assert_eq!(dev_origin(), None);
    }

    #[test]
    fn only_a_debug_build_reads_the_dev_url() {
        let set = || Some("http://localhost:5173/".to_owned());
        assert_eq!(
            dev_url_in(true, set()).as_deref(),
            Some("http://localhost:5173/")
        );
        assert_eq!(dev_url_in(false, set()), None);
        assert_eq!(dev_url_in(true, Some("  ".into())), None);
        assert_eq!(dev_url_in(true, None), None);
    }

    #[test]
    fn a_webview_navigates_only_within_the_app_and_the_dev_server() {
        let app = Policy::test_policy();
        assert!(app.allows_navigation(&format!("{IPC_ORIGIN}/")));
        assert!(app.allows_navigation(&format!("{IPC_ORIGIN}/settings?tab=2#x")));
        assert!(app.allows_navigation("elyra://localhost/index.html"));
        assert!(app.allows_navigation("about:blank"));
        for away in [
            "https://example.com/",
            "http://localhost:5173/",
            "elyra://localhost.evil.example/",
            "elyra://evil@example.com/",
            "data:text/html,<script>alert(1)</script>",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "",
        ] {
            assert!(!app.allows_navigation(away), "{away}");
        }
        // Under `rata dev`: the dev server's exact origin too, nothing like it.
        let dev = Policy::test_policy_with_dev_origin("http://localhost:5173");
        assert!(dev.allows_navigation("http://localhost:5173/settings"));
        assert!(dev.allows_navigation("HTTP://LOCALHOST:5173/"));
        assert!(!dev.allows_navigation("http://localhost:5174/"));
        assert!(!dev.allows_navigation("http://localhost:5173.evil.example/"));
        assert!(!dev.allows_navigation("http://evil.example/?http://localhost:5173"));
    }

    /// WebView2 serves the app at `http://elyra.localhost`: refusing it
    /// there leaves a blank window. Anywhere else it's someone else's.
    #[test]
    fn windows_serves_the_app_over_http_and_nowhere_else_does() {
        let app = Policy::test_policy();
        for url in [
            "http://elyra.localhost/",
            "http://elyra.localhost/index.html",
            "HTTP://ELYRA.LOCALHOST/x",
        ] {
            assert!(app.allows_navigation_on(url, true), "{url}");
            assert!(!app.allows_navigation_on(url, false), "{url}");
        }
        for url in [
            "https://elyra.localhost/",
            "http://elyra.localhost:8080/",
            "http://elyra.localhost.evil.example/",
            "http://evil.elyra.localhost/",
        ] {
            assert!(!app.allows_navigation_on(url, true), "{url}");
        }
        assert!(app.allows_navigation_on("elyra://localhost/", true));
        assert!(app.allows_navigation_on("elyra://localhost/", false));
        assert_eq!(
            IPC_ORIGIN == "http://elyra.localhost",
            cfg!(target_os = "windows")
        );
    }

    #[test]
    fn the_page_is_told_the_number_policy() {
        assert!(!Policy::test_policy().init_script().contains("bigint"));
        let script = Policy::test_policy().with_bigint(true).init_script();
        assert!(script.contains("bigint: true"), "{script}");
        // The premise of RFC 0045's shapes: Rust sends a small i64 small, and
        // a wide one as a uint64 the page can decode as a bigint.
        assert_eq!(rmp_serde::to_vec(&42i64).unwrap(), [42]);
        assert_eq!(rmp_serde::to_vec(&u64::MAX).unwrap()[0], 0xcf);
    }

    #[test]
    fn a_read_only_window_has_no_route_that_changes_something_outside_it() {
        for path in [
            "/__assistant/key",
            "/__presence/editing",
            "/__presence/follow",
            "/__presence/unfollow",
            "/__presence/follow-answer",
            "/__presence/stop-followers",
            "/__presence/route",
            "/__i18n/locale",
            "/__deeplink/other",
            // Handed out once: a Quick Look window would take the main
            // window's documents (RFC 0052).
            "/__documents/initial",
            "/__notify/clicked",
            "/__store/set",
            "/__window/quit",
        ] {
            assert!(!read_only_allows(path), "{path}");
        }
        for path in [
            "/__assistant/prompt",
            "/__assistant/tools",
            "/__presence/join",
            "/__presence/leave",
            "/__listen/join",
            "/__i18n",
            "/__events",
            "/__about",
            "/__deeplink/initial",
            "/__page-error",
            "/__cancel",
            "/__live/invoices_show",
            // A Quick Look may be printed, and made a PDF of (RFC 0062).
            "/__window/print",
            "/__window/pdf",
            "/__window/screens",
        ] {
            assert!(read_only_allows(path), "{path}");
        }
    }
}
