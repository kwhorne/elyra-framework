//! The application builder — Elyra's `Application`.

use std::any::Any;
use std::sync::Arc;
use std::time::Duration;

use crate::about::AboutInfo;
use crate::assets::AssetResolver;
use crate::command::{Command, CommandRegistry};
use crate::container::{Container, Ctx};
use crate::error::Error;
use crate::event::EventBus;
use crate::middleware::Middleware;
use crate::provider::Provider;
use crate::shell;
use crate::window::{UserEvent, WindowConfig, Windows};
#[cfg(feature = "gui")]
use tao::event_loop::EventLoopBuilder;

/// Something in the app's configuration that would fail or do nothing
/// (RFC 0025): a call that needs another one, an updater that couldn't
/// verify an update. [`App::problems`] lists them all; [`App::run`] stops
/// with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem(String);

impl Problem {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// What's wrong and how to fix it.
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Every [`Problem`] the configuration has, as [`Error::Config`] carries
/// them: shown as a list, in `Display` and `Debug` alike, so a
/// `fn main() -> elyra::Result<()>` prints it readably.
#[derive(Clone, PartialEq, Eq)]
pub struct Problems(Vec<Problem>);

impl Problems {
    /// The problems, in the order they were found.
    pub fn list(&self) -> &[Problem] {
        &self.0
    }
}

impl std::fmt::Display for Problems {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0.as_slice() {
            [one] => write!(f, "the app's configuration has a problem: {one}"),
            many => {
                write!(f, "the app's configuration has {} problems:", many.len())?;
                for problem in many {
                    write!(f, "\n  - {problem}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::fmt::Debug for Problems {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

/// `App::on_exit`'s hook (RFC 0053).
type ExitHook = Box<dyn FnOnce(&Ctx) + Send>;

/// Builds and runs an Elyra desktop application.
///
/// ```ignore
/// App::new()
///     .title("My App")
///     .bind(Db::connect()?)
///     .commands(commands![greet, add])
///     .assets(elyra::asset_resolver::<Assets>())
///     .run()
/// ```
///
/// An [`EventBus`] is created automatically, bound into the container (so
/// commands resolve it via `ctx.get::<EventBus>()`), and driven by the shell.
pub struct App {
    container: Container,
    registry: CommandRegistry,
    providers: Vec<Box<dyn Provider>>,
    assets: Option<AssetResolver>,
    bus: EventBus,
    dispatcher: Arc<crate::dispatcher::Dispatcher>,
    /// Bindings that replace whatever providers registered (`App::swap`).
    #[allow(clippy::type_complexity)]
    swaps: Vec<Box<dyn FnOnce(&mut Container)>>,
    windows: Vec<WindowConfig>,
    tray: Option<crate::tray::TrayConfig>,
    icon: Option<crate::Icon>,
    about: AboutInfo,
    persist_window: bool,
    shortcuts: Vec<String>,
    menu: Option<crate::menu::Menu>,
    single_instance: bool,
    stay_in_tray: bool,
    deep_link: Option<String>,
    /// `App::on_exit(..)` (RFC 0053): run once however the app ends.
    exit_hooks: Vec<ExitHook>,
    /// `App::exit_on_signals(..)`: whether `run` installs the signal handlers.
    exit_on_signals: bool,
    /// `App::opens(..)` (RFC 0052): the extensions of the documents the OS
    /// may hand the app.
    opens: Vec<String>,
    on_open: Option<crate::documents::OnOpen>,
    identifier: Option<String>,
    /// `App::microphone(why)` (RFC 0032): why the app listens.
    microphone: Option<String>,
    microphone_max_seconds: Option<u32>,
    /// What the diagnostics the user can send say (RFC 0033), once asked for.
    diagnostics: Option<crate::diagnostics::Setup>,
    csp: Option<String>,
    open_schemes: Vec<String>,
    open_paths: bool,
    sidecar_allow: Vec<String>,
    capabilities: std::collections::HashSet<crate::security::Capability>,
    abilities: Vec<String>,
    #[allow(clippy::type_complexity)]
    event_types: Vec<(
        &'static str,
        fn(&mut specta::Types) -> specta::datatype::DataType,
    )>,
    numbers: crate::codegen::NumberPolicy,
    max_body: usize,
    csp_disabled: bool,
    /// What an AI agent may reach over MCP — `None` until `App::mcp`.
    mcp: Option<crate::mcp::Mcp>,
    /// The app's own assistant (RFC 0011) — `None` until `App::assistant`.
    #[cfg(feature = "ai")]
    assistant: Option<crate::assistant::Assistant>,
    #[cfg(feature = "backend")]
    backend: Option<crate::backend::Backend>,
    #[cfg(feature = "backend")]
    token_store: Option<Arc<dyn crate::auth::TokenStore>>,
    #[cfg(feature = "updater")]
    updater: Option<crate::updater::UpdaterConfig>,
    #[cfg_attr(not(feature = "database"), allow(dead_code))]
    db_url: Option<String>,
    /// `.capture_changes()` (RFC 0043): the database says every write.
    #[cfg(feature = "database")]
    capture_changes: bool,
    #[cfg(feature = "database")]
    migrations: Vec<Box<dyn elyra_db::RustMigration>>,
    #[cfg(feature = "database")]
    seeders: Vec<Box<dyn crate::seeder::Seeder>>,
    #[cfg(feature = "database")]
    live_window: Duration,
}

/// The fully assembled application, ready to run (or inspect in tests).
#[doc(hidden)]
pub struct Prepared {
    pub ctx: Ctx,
    pub policy: crate::security::Policy,
    pub registry: Arc<CommandRegistry>,
    pub bus: EventBus,
    pub assets: Option<AssetResolver>,
    pub windows: Vec<WindowConfig>,
    pub tray: Option<crate::tray::TrayConfig>,
    /// The app's icon, for its windows and its tray (RFC 0028).
    pub icon: Option<crate::Icon>,
    pub about: AboutInfo,
    pub persist_window: bool,
    pub shortcuts: Vec<String>,
    pub menu: Option<crate::menu::Menu>,
    pub single_instance: bool,
    /// Started with the tray only, running until a quit (RFC 0020).
    pub stay_in_tray: bool,
    pub deep_link: Option<String>,
    pub csp: Option<String>,
    /// What an AI agent may reach over MCP, if `App::mcp` was called.
    pub mcp: Option<crate::mcp::Mcp>,
}

impl Prepared {
    /// Call the command `name` from Rust, as the page would (RFC 0054): `args`
    /// is a tuple of its parameters after `Ctx`, like `invoke("name", a, b)`.
    /// It's held to what the page's calls are (the app grants its page
    /// commands, the command's ability, the inspector's mask, the signed-in
    /// user's abilities with a backend, the size and depth of the arguments)
    /// and goes through the same dispatch, with the app's middleware and
    /// validation. For a command-line twin that takes a command's name from its
    /// own arguments; a tool that wants none of that calls the function.
    ///
    /// `T` is decoded from the command's MessagePack answer. For an answer to
    /// print, [`call_json`](Self::call_json) reads any of them.
    ///
    /// ```ignore
    /// let app = App::new().provider(Db::provider()).commands(commands![export_csv]).prepare();
    /// let rows: Vec<Row> = app.call("export_csv", ("customers",)).await?;
    /// ```
    pub async fn call<T: serde::de::DeserializeOwned>(
        &self,
        name: &str,
        args: impl serde::Serialize,
    ) -> crate::Result<T> {
        let bytes = self.call_raw(name, args).await?;
        rmp_serde::from_slice(&bytes).map_err(|e| Error::Decode(e.to_string()))
    }

    /// [`call`](Self::call), with the answer as JSON, as the page sees it: a
    /// map's integer keys are strings of their digits (JSON's keys are
    /// strings), bytes are arrays of numbers, and a float JSON can't hold is
    /// `null`.
    ///
    /// ```ignore
    /// println!("{}", app.call_json("qty_by_line", (order_id,)).await?);
    /// ```
    pub async fn call_json(
        &self,
        name: &str,
        args: impl serde::Serialize,
    ) -> crate::Result<serde_json::Value> {
        let bytes = self.call_raw(name, args).await?;
        let value =
            rmpv::decode::read_value(&mut &bytes[..]).map_err(|e| Error::Decode(e.to_string()))?;
        Ok(as_json(value))
    }

    async fn call_raw(&self, name: &str, args: impl serde::Serialize) -> crate::Result<Vec<u8>> {
        use crate::security::Capability;
        let refused = |kind: &'static str, message: String| Err(Error::Kind { kind, message });
        if !self.policy.grants(Capability::Commands) {
            return refused(
                "forbidden",
                "the app doesn't grant its page commands (Capability::Commands)".into(),
            );
        }
        #[cfg(feature = "backend")]
        let abilities = self.ctx.try_get::<crate::abilities::Abilities>();
        #[cfg(feature = "backend")]
        let user = abilities
            .as_deref()
            .map(|a| a as &dyn crate::security::UserAbilities);
        #[cfg(not(feature = "backend"))]
        let user: Option<&dyn crate::security::UserAbilities> = None;
        if let Some((_, kind, message)) =
            crate::shell::command_denied(&self.policy, &self.registry, user, None, name)
        {
            return refused(kind, message);
        }
        let body = rmp_serde::to_vec(&args).map_err(|e| Error::Encode(e.to_string()))?;
        if let Err(e) = crate::wire::check(&body, self.policy.max_body()) {
            return refused("bad-request", e.to_string());
        }
        self.registry
            .clone()
            .dispatch(self.ctx.clone(), name, &body)
            .await
    }
}

/// A command's MessagePack answer as JSON, as the page would see it.
fn as_json(value: rmpv::Value) -> serde_json::Value {
    use rmpv::Value as M;
    use serde_json::Value as J;
    match value {
        M::Nil => J::Null,
        M::Boolean(b) => J::Bool(b),
        M::Integer(n) => n
            .as_i64()
            .map(J::from)
            .or_else(|| n.as_u64().map(J::from))
            .unwrap_or(J::Null),
        M::F32(f) => serde_json::Number::from_f64(f64::from(f)).map_or(J::Null, J::Number),
        M::F64(f) => serde_json::Number::from_f64(f).map_or(J::Null, J::Number),
        M::String(s) => J::String(s.into_str().unwrap_or_default()),
        M::Binary(bytes) => J::Array(bytes.into_iter().map(J::from).collect()),
        M::Array(items) => J::Array(items.into_iter().map(as_json).collect()),
        M::Map(entries) => J::Object(
            entries
                .into_iter()
                .map(|(key, value)| {
                    let key = match key {
                        M::String(s) => s.into_str().unwrap_or_default(),
                        M::Integer(n) => n.to_string(),
                        other => as_json(other).to_string(),
                    };
                    (key, as_json(value))
                })
                .collect(),
        ),
        M::Ext(_, _) => J::Null,
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self {
            container: Container::new(),
            registry: CommandRegistry::new(),
            providers: Vec::new(),
            assets: None,
            bus: EventBus::new(),
            dispatcher: Arc::new(crate::dispatcher::Dispatcher::new()),
            swaps: Vec::new(),
            windows: vec![WindowConfig::default()],
            tray: None,
            icon: None,
            about: AboutInfo::default(),
            persist_window: false,
            shortcuts: Vec::new(),
            menu: None,
            single_instance: false,
            stay_in_tray: false,
            deep_link: None,
            exit_hooks: Vec::new(),
            exit_on_signals: true,
            opens: Vec::new(),
            on_open: None,
            identifier: None,
            microphone: None,
            microphone_max_seconds: None,
            diagnostics: None,
            csp: None,
            open_schemes: Vec::new(),
            open_paths: true,
            sidecar_allow: Vec::new(),
            capabilities: crate::security::Capability::defaults()
                .iter()
                .copied()
                .collect(),
            abilities: Vec::new(),
            event_types: Vec::new(),
            numbers: crate::codegen::NumberPolicy::default(),
            max_body: crate::wire::DEFAULT_MAX_BODY,
            csp_disabled: false,
            mcp: None,
            #[cfg(feature = "ai")]
            assistant: None,
            #[cfg(feature = "backend")]
            backend: None,
            #[cfg(feature = "backend")]
            token_store: None,
            #[cfg(feature = "updater")]
            updater: None,
            db_url: None,
            #[cfg(feature = "database")]
            capture_changes: false,
            #[cfg(feature = "database")]
            migrations: Vec::new(),
            #[cfg(feature = "database")]
            seeders: Vec::new(),
            #[cfg(feature = "database")]
            live_window: crate::live::DEFAULT_BATCH_WINDOW,
        }
    }

    /// The Laravel backend the app works with (RFC 0005), resolvable as
    /// `ctx.get::<Backend>()`. It sends through the app's `Http`, so a test's
    /// `App::swap(Http::fake(..))` answers it.
    #[cfg(feature = "backend")]
    pub fn backend(mut self, backend: crate::backend::Backend) -> Self {
        self.backend = Some(backend);
        self
    }

    /// The app's own buttons on Laravel's notices in the OS (RFC 0103),
    /// by the notice's kind: *Approve* on an approval's, say. Pressed, the
    /// handler runs in the background as the signed-in user.
    #[cfg(feature = "backend")]
    pub fn notification_actions(self, actions: crate::notifications::NotificationActions) -> Self {
        self.bind(actions)
    }

    /// Where the backend's token is kept: the OS keychain unless this says
    /// otherwise. `TestApp` uses memory, so a test never touches the keychain.
    #[cfg(feature = "backend")]
    pub fn token_store(mut self, store: Arc<dyn crate::auth::TokenStore>) -> Self {
        self.token_store = Some(store);
        self
    }

    /// `TestApp`'s default: tokens in memory, unless the test chose a store.
    #[cfg(feature = "backend")]
    pub(crate) fn with_test_token_store(mut self) -> Self {
        if self.token_store.is_none() {
            self.token_store = Some(Arc::new(crate::auth::MemoryTokens::new()));
        }
        self
    }

    /// Expose commands to AI agents over MCP (RFC 0003): the ones whose `can`
    /// ability `mcp` grants. Nothing is exposed until this is called.
    pub fn mcp(mut self, mcp: crate::mcp::Mcp) -> Self {
        self.mcp = Some(mcp);
        self
    }

    /// The app's own assistant (RFC 0011): the commands `assistant` grants,
    /// as a model's tools, for the signed-in user. Each window talks to it on
    /// `/__assistant/*` and hears it on [`assistant::CHANNEL`](crate::assistant::CHANNEL).
    /// The model is the container's `elyra::ai::Ai` (`AiProvider`).
    #[cfg(feature = "ai")]
    pub fn assistant(mut self, assistant: crate::assistant::Assistant) -> Self {
        self.assistant = Some(assistant);
        self
    }

    /// Grant the frontend a native [`Capability`](crate::security::Capability).
    ///
    /// The everyday ones (commands, window control, store/cache reads + writes,
    /// storage reads + writes, queue, sidecar, system, autostart, update check)
    /// are granted by default. The destructive ones — `StoreClear`, `CacheFlush`,
    /// `StorageDelete`, `UpdaterInstall` — must be granted explicitly:
    ///
    /// ```no_run
    /// # use elyra::{App, security::Capability};
    /// App::new().allow_frontend(Capability::UpdaterInstall);
    /// ```
    pub fn allow_frontend(mut self, capability: crate::security::Capability) -> Self {
        self.capabilities.insert(capability);
        self
    }

    /// Revoke a capability from the frontend (e.g. keep the settings store
    /// Rust-only). Commands stay available unless you revoke `Capability::Commands`.
    pub fn deny_frontend(mut self, capability: crate::security::Capability) -> Self {
        self.capabilities.remove(&capability);
        self
    }

    /// Grant the frontend an **ability** declared by `#[command(can = "…")]`.
    ///
    /// `Capability::Commands` opens `/__cmd/*` as one grant, so a single XSS
    /// reaches every command the app registers. Marking a command with an
    /// ability takes it back out of that blanket grant:
    ///
    /// ```ignore
    /// #[command(can = "posts.delete")]
    /// async fn delete_post(ctx: Ctx, id: i64) -> elyra::Result<()> { /* … */ }
    /// ```
    ///
    /// ```no_run
    /// # use elyra::App;
    /// // Without this, `delete_post` answers 403 — the command is still callable
    /// // from Rust, just not from the webview.
    /// App::new().allow_ability("posts.delete");
    /// ```
    ///
    /// A grant may end in `*` to cover a namespace (`"posts.*"`), and `"*"`
    /// grants every ability — useful when the declarations are documentation
    /// rather than a boundary.
    pub fn allow_ability(mut self, ability: impl Into<String>) -> Self {
        self.abilities.push(ability.into());
        self
    }

    /// Grant several abilities at once. See [`allow_ability`](Self::allow_ability).
    ///
    /// ```no_run
    /// # use elyra::App;
    /// App::new().allow_abilities(["posts.create", "posts.update"]);
    /// ```
    pub fn allow_abilities<I, S>(mut self, abilities: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.abilities.extend(abilities.into_iter().map(Into::into));
        self
    }

    /// Declare the payload type of an event channel, so `rata codegen` can emit a
    /// typed `channel()` for it.
    ///
    /// ```no_run
    /// # use elyra::App;
    /// # #[derive(serde::Serialize, specta::Type)] struct Progress { percent: u8 }
    /// App::new().event::<Progress>("progress");
    /// ```
    ///
    /// The frontend then gets `channel("progress")` typed as `Progress` — and an
    /// unknown channel name is a compile error instead of a silent `undefined`.
    pub fn event<T: specta::Type + 'static>(mut self, channel: &'static str) -> Self {
        self.event_types
            .push((channel, |types| T::definition(types)));
        self
    }

    /// Export 64-bit integers as `bigint` instead of `number`.
    ///
    /// MessagePack carries `i64` losslessly on the wire, but JS `number` starts
    /// losing precision past 2^53. Turn this on when the app really moves such
    /// values (ids from an external system, byte counts of huge files).
    pub fn codegen_bigint(mut self) -> Self {
        self.numbers = crate::codegen::NumberPolicy::BigInt;
        self
    }

    /// Maximum accepted request body on the IPC routes (default 16 MiB).
    /// Bodies above this are refused with `413` before any decoding.
    pub fn max_request_body(mut self, bytes: usize) -> Self {
        self.max_body = bytes;
        self
    }

    /// Serve HTML without any `Content-Security-Policy`.
    ///
    /// Elyra sends [`DEFAULT_CSP`](crate::security::DEFAULT_CSP) unless you
    /// override it with [`csp`](App::csp). Only disable it while debugging a
    /// policy problem — a webview with native capabilities and no CSP turns any
    /// injected script into an attacker's foothold.
    pub fn csp_disabled(mut self) -> Self {
        self.csp_disabled = true;
        self.csp = None;
        self
    }

    /// Allow extra URL schemes for `shell.open` from the frontend.
    ///
    /// `http`, `https`, and `mailto` are always allowed; everything else — and
    /// any executable file — is refused, because "open with the OS default
    /// handler" must not become "run this program". See [`crate::security`].
    ///
    /// ```no_run
    /// # use elyra::App;
    /// App::new().allow_open_schemes(["slack", "zoommtg"]);
    /// ```
    pub fn allow_open_schemes<I, S>(mut self, schemes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.open_schemes.extend(
            schemes
                .into_iter()
                .map(|s| s.into().trim().to_ascii_lowercase()),
        );
        self
    }

    /// Refuse local paths in `shell.open` (URL schemes only). Use this when the
    /// frontend never needs to reveal a file in Finder/Explorer.
    pub fn deny_open_paths(mut self) -> Self {
        self.open_paths = false;
        self
    }

    /// Allow the **frontend** to spawn `program` as a sidecar process.
    ///
    /// Default deny: without this, `/__sidecar/spawn` refuses everything, since
    /// an unrestricted spawn endpoint turns any script in the webview into
    /// arbitrary code execution. A bare name (`"ffmpeg"`) also matches an
    /// absolute path ending in that name; an entry given as a path must match
    /// exactly. Rust-side `Sidecar::spawn` is unaffected.
    ///
    /// ```no_run
    /// # use elyra::App;
    /// App::new().sidecar_allow("ffmpeg");
    /// ```
    pub fn sidecar_allow(mut self, program: impl Into<String>) -> Self {
        self.sidecar_allow.push(program.into());
        self
    }

    /// The developer's inspector (RFC 0014): on in a debug build (⌘⌥E /
    /// Ctrl+Alt+E), and not compiled into a release at all. `false` turns
    /// it off in debug too.
    ///
    /// ```no_run
    /// # use elyra::App;
    /// App::new().inspector(false);
    /// ```
    pub fn inspector(mut self, on: bool) -> Self {
        if !on {
            self.container.bind(crate::inspector::InspectorOff);
        }
        self
    }

    /// The screen in several states at once (RFC 0034): frames side by
    /// side, each a window with its own look and fewer abilities, opened
    /// with ⌘⌥⇧E (Ctrl+Alt+Shift+E), the inspector's **Matrix** button or
    /// `rata dev --matrix`. Debug builds only: in a release it does nothing.
    /// Without it, an app gets four frames: as it is, light, more contrast,
    /// and without abilities.
    ///
    /// ```no_run
    /// # use elyra::App;
    /// App::new().matrix(|m| {
    ///     m.frame("Admin");
    ///     m.frame("Can't delete").light().deny_abilities(["*.delete"]);
    ///     m.frame("Narrow").size(380.0, 720.0);
    /// });
    /// ```
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    pub fn matrix(mut self, frames: impl FnOnce(&mut crate::matrix::Matrix)) -> Self {
        #[cfg(debug_assertions)]
        {
            let mut matrix = crate::matrix::Matrix::default();
            frames(&mut matrix);
            self.container.bind(matrix);
        }
        #[cfg(not(debug_assertions))]
        let _ = frames;
        self
    }

    /// Bind a singleton into the container, resolvable via `ctx.get::<T>()`.
    pub fn bind<T: Any + Send + Sync>(mut self, value: T) -> Self {
        self.container.bind(value);
        self
    }

    /// Bind a shared value under `T`, which may be a trait object:
    /// `App::new().bind_as::<dyn Mailer>(Arc::new(SmtpMailer::new()))`, then
    /// `ctx.get::<dyn Mailer>()`. See [`Container::bind_as`].
    pub fn bind_as<T: ?Sized + Send + Sync + 'static>(mut self, value: Arc<T>) -> Self {
        self.container.bind_as(value);
        self
    }

    /// Bind a singleton built on first resolution, with a full [`Ctx`] — so it
    /// may depend on other bindings regardless of registration order. See
    /// [`Container::bind_lazy`].
    pub fn bind_lazy<T: ?Sized + Send + Sync + 'static>(
        mut self,
        build: impl Fn(&Ctx) -> Arc<T> + Send + Sync + 'static,
    ) -> Self {
        self.container.bind_lazy(build);
        self
    }

    /// Replace a binding **after** every provider has registered — Laravel's
    /// `$this->swap()`. `bind` happens before providers, so a provider would
    /// overwrite it; `swap` wins. The tool for putting a fake in place:
    ///
    /// ```ignore
    /// let app = TestApp::new(
    ///     App::new()
    ///         .provider(QueueProvider::new())
    ///         .swap(Queue::fake())             // QueueProvider's queue is replaced
    ///         .commands(commands![export]),
    /// );
    /// app.invoke_ok::<()>("export", ()).await;
    /// app.get::<Queue>().assert_pushed("export");
    /// ```
    pub fn swap<T: Any + Send + Sync>(mut self, value: T) -> Self {
        self.swaps
            .push(Box::new(move |c: &mut Container| c.bind(value)));
        self
    }

    /// [`swap`](Self::swap) for a binding under a trait object:
    /// `.swap_as::<dyn Mailer>(Arc::new(FakeMailer::default()))`.
    pub fn swap_as<T: ?Sized + Send + Sync + 'static>(mut self, value: Arc<T>) -> Self {
        self.swaps
            .push(Box::new(move |c: &mut Container| c.bind_as(value)));
        self
    }

    /// Run `listener` whenever an `E` is dispatched with `ctx.dispatch(..)` —
    /// Laravel's `Event::listen`. See [`Dispatcher`](crate::Dispatcher).
    ///
    /// ```ignore
    /// App::new().listen(|e: OrderShipped, ctx: Ctx| async move {
    ///     ctx.get::<Mailer>().shipped(e.order_id).await
    /// })
    /// ```
    pub fn listen<E, F, Fut>(self, listener: F) -> Self
    where
        E: Clone + Send + Sync + 'static,
        F: Fn(E, Ctx) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = crate::Result<()>> + Send + 'static,
    {
        self.dispatcher.listen(listener);
        self
    }

    /// Forward every dispatched `E` to the frontend on `channel`, typed in the
    /// generated bindings — Laravel's `ShouldBroadcast`, end to end:
    ///
    /// ```ignore
    /// App::new().broadcast::<OrderShipped>("orders:shipped");
    /// ctx.dispatch(OrderShipped { order_id: 7 }).await?;   // Rust side
    /// channel("orders:shipped")                              // Svelte: typed OrderShipped
    /// ```
    pub fn broadcast<E>(self, channel: &'static str) -> Self
    where
        E: serde::Serialize + specta::Type + Clone + Send + Sync + 'static,
    {
        self.dispatcher.broadcast::<E>(channel);
        self.event::<E>(channel)
    }

    /// Register commands, typically via the `commands![...]` macro.
    pub fn commands(mut self, cmds: Vec<Box<dyn Command>>) -> Self {
        self.registry.extend(cmds);
        self
    }

    /// Register a service provider (`register` runs before all `boot`s).
    pub fn provider(mut self, provider: impl Provider) -> Self {
        self.providers.push(Box::new(provider));
        self
    }

    /// Add a command middleware. Outermost-first: the first added wraps the rest.
    pub fn middleware(mut self, middleware: impl Middleware) -> Self {
        self.registry.add_middleware(Arc::new(middleware));
        self
    }

    /// Register a **named** middleware a command can ask for with
    /// `#[command(middleware = ["name"])]` — Laravel's middleware aliases. It
    /// runs only for commands that name it, inside the global middleware.
    ///
    /// ```ignore
    /// App::new()
    ///     .middleware_alias("auth", RequireSession)
    ///     .commands(commands![delete_account]);
    ///
    /// #[command(middleware = ["auth"])]
    /// async fn delete_account(ctx: Ctx) -> Result<()> { /* … */ }
    /// ```
    ///
    /// A command naming an alias that isn't registered stops the app at startup
    /// with the command and the name — it never runs without its middleware.
    pub fn middleware_alias(
        mut self,
        name: impl Into<String>,
        middleware: impl Middleware,
    ) -> Self {
        self.registry.alias_middleware(name, Arc::new(middleware));
        self
    }

    /// Register a named **group** of aliases (or other groups), so a command
    /// can ask for several at once: `.middleware_group("admin", ["auth", "audit"])`
    /// then `#[command(middleware = ["admin"])]`. Members run in the listed
    /// order; a middleware reached twice through groups runs once.
    pub fn middleware_group<I, S>(mut self, name: impl Into<String>, members: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.registry
            .middleware_group(name, members.into_iter().map(Into::into).collect());
        self
    }

    /// Set the frontend asset resolver (usually `elyra::asset_resolver::<A>()`).
    pub fn assets(mut self, resolver: AssetResolver) -> Self {
        self.assets = Some(resolver);
        self
    }

    /// Set an explicit event coalescing window (default: none). A small window
    /// (~8ms) forces frame-level batching of sustained, time-spaced streams.
    pub fn batch_window(mut self, window: Duration) -> Self {
        self.bus = EventBus::with_batch_window(window);
        self
    }

    /// A clone of the application's event bus — for emitting from background
    /// threads or tasks started in `main`, outside any command.
    pub fn events(&self) -> EventBus {
        self.bus.clone()
    }

    /// Set the primary window's title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.windows[0].title = title.into();
        self
    }

    /// Set the primary window's initial inner size in logical pixels.
    pub fn size(mut self, width: f64, height: f64) -> Self {
        self.windows[0].width = width;
        self.windows[0].height = height;
        self
    }

    /// Set the primary window's minimum inner size in logical pixels.
    pub fn min_size(mut self, width: f64, height: f64) -> Self {
        self.windows[0].min_size = Some((width, height));
        self
    }

    /// Whether the primary window can be resized (default: true).
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.windows[0].resizable = resizable;
        self
    }

    /// Whether the primary window has native decorations (default: true).
    pub fn decorations(mut self, decorations: bool) -> Self {
        self.windows[0].decorations = decorations;
        self
    }

    /// Keep the primary window above others (default: false).
    pub fn always_on_top(mut self, always_on_top: bool) -> Self {
        self.windows[0].always_on_top = always_on_top;
        self
    }

    /// Make the primary window see-through where the page draws nothing
    /// (default: false); see [`WindowConfig::transparent`].
    pub fn transparent(mut self, transparent: bool) -> Self {
        self.windows[0].transparent = transparent;
        self
    }

    /// Open the primary window on this screen, at this place
    /// ([`WindowConfig::place`]). A place kept by
    /// [`persist_window_state`](Self::persist_window_state) goes first.
    pub fn place(mut self, placement: crate::screen::Placement) -> Self {
        self.windows[0].placement = Some(placement);
        self
    }

    /// Add an additional window to open at startup.
    pub fn window(mut self, config: WindowConfig) -> Self {
        self.windows.push(config);
        self
    }

    /// Set the metadata shown in the framework's built-in About dialog.
    ///
    /// On macOS the standard **About &lt;App&gt;** menu item opens the dialog; from
    /// the frontend, call `openAbout()` (exported by `@elyra/runtime`) to open
    /// it from a button.
    pub fn about(mut self, about: AboutInfo) -> Self {
        self.about = about;
        self
    }

    /// Remember the primary window's size, position, and maximized state between
    /// runs (stored under the OS config directory, keyed by the About name).
    /// A position on a screen that's no longer there isn't put back.
    pub fn persist_window_state(mut self) -> Self {
        self.persist_window = true;
        self
    }

    /// Register an OS-level global keyboard shortcut (`shortcuts` feature).
    /// The accelerator (e.g. `"CmdOrCtrl+Shift+P"`) fires the `elyra:shortcut`
    /// event on the frontend, carrying the accelerator string.
    #[cfg(feature = "shortcuts")]
    pub fn global_shortcut(mut self, accelerator: impl Into<String>) -> Self {
        self.shortcuts.push(accelerator.into());
        self
    }

    /// Set a native application menu. Custom submenus are appended after the
    /// standard app + Edit menus; item clicks emit `elyra:menu` (rendered on
    /// macOS — see [`crate::menu`]).
    /// Ensure only one instance of the app runs. Later launches focus this
    /// window and forward their command line (e.g. a deep-link URL) on the
    /// `elyra:second-instance` channel, then exit. See [single-instance](https://github.com/kwhorne/elyra-framework/blob/main/docs/single-instance.md).
    pub fn single_instance(mut self) -> Self {
        self.single_instance = true;
        self
    }

    /// Override the `Content-Security-Policy` served with HTML responses on the
    /// `elyra://` protocol.
    ///
    /// [`DEFAULT_CSP`](crate::security::DEFAULT_CSP) is applied automatically; use
    /// this when the app needs to widen it (e.g. an external image host), and
    /// [`csp_disabled`](App::csp_disabled) to turn it off entirely.
    pub fn csp(mut self, policy: impl Into<String>) -> Self {
        self.csp = Some(policy.into());
        self.csp_disabled = false;
        self
    }

    /// Register a custom URL scheme (e.g. `"myapp"` for `myapp://…` links).
    /// The launch URL is available via the runtime's `deepLink.initial()`; later
    /// URLs arrive on `elyra:deep-link`. See [deep-linking](https://github.com/kwhorne/elyra-framework/blob/main/docs/single-instance.md).
    pub fn deep_link(mut self, scheme: impl Into<String>) -> Self {
        self.deep_link = Some(scheme.into());
        self
    }

    /// Run `hook` once when the app ends, whichever way (RFC 0053): the last
    /// window closed, Quit, a relaunch into an update, the end of an `--mcp`
    /// run, or a signal from the OS. For what the app started outside
    /// itself: a tunnel, a server, a lock file. The process ends without
    /// running destructors, so a `Drop` can't do it. Hooks run last added
    /// first; keep them quick. See [`crate::exit`].
    ///
    /// ```ignore
    /// App::new().on_exit(|ctx| ctx.get::<Tunnels>().close_all())
    /// ```
    pub fn on_exit(mut self, hook: impl FnOnce(&Ctx) + Send + 'static) -> Self {
        self.exit_hooks.push(Box::new(hook));
        self
    }

    /// Whether [`run`](Self::run) installs handlers that run the exit hooks
    /// before `SIGINT`, `SIGTERM` and `SIGHUP` (Unix), and the console's and
    /// the session's end (Windows), end the process. On by default; off for
    /// an app that handles those itself, and then calls
    /// [`exit::run`](crate::exit::run) on its own.
    pub fn exit_on_signals(mut self, on: bool) -> Self {
        self.exit_on_signals = on;
        self
    }

    /// The extensions of the documents this app opens from the OS (RFC 0052):
    /// double-clicked in Finder or Explorer, dropped on its icon, chosen in
    /// "Open With", or named on its command line. `rata bundle` registers
    /// the types from `[[bundle.documents]]`; this says what the running app
    /// takes, so a file of another type handed to it is turned away.
    ///
    /// The launch's files are `documents.initial()` in `@elyra/runtime`,
    /// later ones `documents.onOpen(..)`: each a
    /// [`ChosenFile`](crate::files::ChosenFile) of kind
    /// [`Document`](crate::files::FileChoice::Document). Pair it with
    /// [`single_instance`](Self::single_instance) so a second double-click
    /// reaches this process on Windows and Linux. See
    /// [documents](https://github.com/kwhorne/elyra-framework/blob/main/docs/documents.md).
    ///
    /// ```ignore
    /// App::new().opens(["kver"]).single_instance()
    /// ```
    pub fn opens<I, S>(mut self, extensions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.opens.extend(
            extensions
                .into_iter()
                .map(|e| e.into().to_ascii_lowercase()),
        );
        self
    }

    /// Hear each batch of documents the OS opens (RFC 0052) in Rust first:
    /// to open a window per document, or keep a list of recent ones. The
    /// page still gets them. Needs [`opens`](Self::opens).
    ///
    /// ```ignore
    /// App::new().opens(["kver"]).on_open(|ctx, files| {
    ///     for file in files { ctx.get::<Recents>().add(file.path()); }
    /// })
    /// ```
    pub fn on_open(
        mut self,
        f: impl Fn(&Ctx, Vec<crate::files::ChosenFile>) + Send + Sync + 'static,
    ) -> Self {
        self.on_open = Some(Arc::new(f));
        self
    }

    /// The app's identifier, as `[bundle] identifier` in `elyra.toml`
    /// (`"com.example.notes"`). Windows shows the app's notifications under
    /// it, with the app's name and icon ([RFC 0030](https://github.com/kwhorne/elyra-framework/blob/main/docs/proposals/0030-windows-app-identity.md));
    /// without it, one made of the app's name (`Notes` → `notes`).
    pub fn identifier(mut self, identifier: impl Into<String>) -> Self {
        self.identifier = Some(identifier.into());
        self
    }

    pub fn menu(mut self, menu: crate::menu::Menu) -> Self {
        self.menu = Some(menu);
        self
    }

    /// Enable the framework's built-in update flow (`updater` feature).
    ///
    /// The shell exposes `/__update/check`, `/__update/install` and
    /// `/__update/restart` and emits progress on the `elyra:update` event
    /// channel; `@elyra/runtime` renders the update toast from those events.
    /// A silent check is opt-in via
    /// [`UpdaterConfig::auto_check`](crate::updater::UpdaterConfig::auto_check).
    /// [`UpdaterConfig::from_backend`](crate::updater::UpdaterConfig::from_backend)
    /// asks the signed-in user's server instead of a fixed URL (RFC 0024).
    #[cfg(feature = "updater")]
    pub fn updater(mut self, config: crate::updater::UpdaterConfig) -> Self {
        self.updater = Some(config);
        self
    }

    /// Configure a system tray icon + menu. Menu clicks arrive on the `"tray"`
    /// event channel; a `Quit` item closes the app.
    #[cfg(feature = "tray")]
    pub fn tray(mut self, config: crate::tray::TrayConfig) -> Self {
        self.tray = Some(config);
        self
    }

    /// The app's icon ([RFC 0028](https://github.com/kwhorne/elyra-framework/blob/main/docs/proposals/0028-tray-and-icons.md)):
    /// in its windows' title bars and the taskbar on Windows, and the
    /// window switcher on Linux; the tray's too, when the tray has none of
    /// its own. macOS takes the Dock's from the bundle (`rata bundle`), so
    /// there it's only the tray's.
    ///
    /// ```ignore
    /// App::new().icon(Icon::png(include_bytes!("../icons/app.png")))
    /// ```
    pub fn icon(mut self, icon: crate::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Make the tray the app's home ([RFC 0020](https://github.com/kwhorne/elyra-framework/blob/main/docs/proposals/0020-stay-in-tray.md)):
    /// it starts with the icon only (its windows made, hidden), closing the
    /// main window hides it, and the app runs until a quit — the tray's
    /// Quit item, ⌘Q, or `Windows::quit()`. On macOS it's out of the Dock
    /// while no window is shown. Turns on [`App::single_instance`]: opening
    /// the app again shows the main window.
    ///
    /// Needs [`App::tray`]: without an icon the app would be unreachable, so
    /// it doesn't start.
    #[cfg(feature = "tray")]
    pub fn stay_in_tray(mut self) -> Self {
        self.stay_in_tray = true;
        self.single_instance = true;
        self
    }

    /// Let the frontend record from the microphone (RFC 0032), saying `why`
    /// to the user: `rata bundle` writes it in the `.app`'s `Info.plist`,
    /// which macOS shows when it asks, and without which it ends a bundled
    /// app that listens. Grants [`Capability::Microphone`](crate::security::Capability::Microphone)
    /// (`/__mic/*`). Needs elyra's `microphone` feature.
    ///
    /// ```ignore
    /// App::new().microphone("Notes uses the microphone to let you dictate.")
    /// ```
    pub fn microphone(mut self, why: impl Into<String>) -> Self {
        self.microphone = Some(why.into());
        self.capabilities
            .insert(crate::security::Capability::Microphone);
        self
    }

    /// Let the user save diagnostics to send (RFC 0033): one plain-text file
    /// with the app's and Elyra's versions, the system, the connection, the
    /// outbox, the updates, the windows, the page's errors and the end of the
    /// log, with every token and secret left out. Adds **Help → Save
    /// Diagnostics…** to the app's menu, grants
    /// [`Capability::Diagnostics`](crate::security::Capability::Diagnostics)
    /// for `diagnostics.save()` / `diagnostics.text()` in `@elyra/runtime`,
    /// and lets [`TrayConfig::diagnostics`](crate::tray::TrayConfig::diagnostics)
    /// put the item in the tray's menu. Needs elyra's `system` feature, for
    /// the save dialog.
    ///
    /// ```ignore
    /// App::new().diagnostics()
    /// ```
    pub fn diagnostics(mut self) -> Self {
        self.diagnostics.get_or_insert_with(Default::default);
        self.capabilities
            .insert(crate::security::Capability::Diagnostics);
        self
    }

    /// [`diagnostics`](Self::diagnostics), with sections of the app's own
    /// after the framework's: called each time the file is made.
    ///
    /// ```ignore
    /// App::new().diagnostics_with(|d| {
    ///     d.section("Sync", format!("last full sync: {}", last_sync()));
    /// })
    /// ```
    pub fn diagnostics_with(
        self,
        sections: impl Fn(&mut crate::diagnostics::Diagnostics) + Send + Sync + 'static,
    ) -> Self {
        let mut app = self.diagnostics();
        if let Some(setup) = app.diagnostics.as_mut() {
            setup.add(sections);
        }
        app
    }

    /// Stop each recording after `seconds`: less than the 300 it's at most.
    pub fn microphone_max_seconds(mut self, seconds: u32) -> Self {
        self.microphone_max_seconds = Some(seconds);
        self
    }

    /// Connect a database (lazily) and bind it as [`Database`] in the container.
    /// The URL scheme picks the driver: `sqlite:` / `mysql:` / `postgres:`.
    ///
    /// [`Database`]: elyra_db::Database
    #[cfg(feature = "database")]
    pub fn database(mut self, url: impl Into<String>) -> Self {
        self.db_url = Some(url.into());
        self
    }

    /// Every write seen (RFC 0043): the database itself says which tables
    /// changed, however they were changed — raw SQL, a migration, a sidecar,
    /// another process — and the live queries that read them re-run. See
    /// [`Database::capture_changes`](elyra_db::Database::capture_changes).
    #[cfg(feature = "database")]
    pub fn capture_changes(mut self) -> Self {
        self.capture_changes = true;
        self
    }

    /// Register Rust migrations (built with the
    /// [`Schema`](elyra_db::Schema) builder).
    ///
    /// Run them with `ELYRA_MIGRATE=up cargo run` (or `=down` to roll back the
    /// last batch): the app applies them and exits without opening a window, the
    /// same trick `rata codegen` uses. `.sql` migrations in the migrations
    /// directory keep working through `rata migrate` and share the same history
    /// table.
    #[cfg(feature = "database")]
    pub fn migrations(mut self, migrations: Vec<Box<dyn elyra_db::RustMigration>>) -> Self {
        self.migrations.extend(migrations);
        self
    }

    /// Register a database seeder, runnable with `ELYRA_SEED=1 cargo run`.
    #[cfg(feature = "database")]
    pub fn seeder(mut self, seeder: impl crate::seeder::Seeder + 'static) -> Self {
        self.seeders.push(Box::new(seeder));
        self
    }

    /// How long live queries gather changes before re-running what they
    /// affect — one frame (16 ms) by default; `Duration::ZERO` re-runs at once.
    #[cfg(feature = "database")]
    pub fn live_batch_window(mut self, window: Duration) -> Self {
        self.live_window = window;
        self
    }

    /// Register several seeders at once — `rata`'s resource registry hands
    /// them over as a list (`.seeders(resources::seeders())`).
    #[cfg(feature = "database")]
    pub fn seeders(mut self, seeders: Vec<Box<dyn crate::seeder::Seeder>>) -> Self {
        self.seeders.extend(seeders);
        self
    }
    /// Everything in the configuration that would fail or do nothing, all
    /// at once (RFC 0025), without starting anything: empty for an app
    /// that's set up right. [`run`](Self::run) returns them as an error, and
    /// [`prepare`](Self::prepare) panics with them.
    ///
    /// ```ignore
    /// #[test]
    /// fn the_app_is_configured() {
    ///     assert_eq!(app::build().problems(), vec![]);
    /// }
    /// ```
    ///
    /// What a provider binds (a database for `Backend::offline()`, an
    /// assistant) is known only once it has run, and is checked then.
    pub fn problems(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        // The menu's ids say which item was clicked (RFC 0055).
        if let Some(menu) = &self.menu {
            problems.extend(menu.problems().into_iter().map(Problem::new));
        }
        // Document types (RFC 0052): an extension as the OS sees it.
        for ext in &self.opens {
            let valid = !ext.is_empty()
                && ext
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !valid {
                problems.push(Problem::new(format!(
                    "App::opens: \"{ext}\" isn't an extension: letters, digits, `-` or `_`, \
                     without the dot (\"kver\", not \".kver\")"
                )));
            }
        }
        if self.on_open.is_some() && self.opens.is_empty() {
            problems.push(Problem::new(
                "App::on_open(..) hears the documents App::opens([..]) takes: \
                 without opens, none arrive",
            ));
        }
        // An app that stays in the tray (RFC 0020) without one couldn't be
        // reached.
        if self.stay_in_tray && self.tray.is_none() {
            problems.push(Problem::new(
                "App::stay_in_tray() needs a tray: add .tray(TrayConfig::new()..), \
                 or the app would run with no way to reach it",
            ));
        }
        #[cfg(feature = "backend")]
        if let Some(backend) = &self.backend {
            if backend.broadcasting_config().is_none() {
                // Each of these arrives through broadcasting: without it,
                // none would.
                if backend.notifications_config().is_some() {
                    problems.push(Problem::new(
                        "Backend::notifications() needs broadcasting to hear them: \
                         add .broadcasting(Broadcasting::pusher(key)) to the Backend",
                    ));
                }
                if !backend.presence_config().is_empty() {
                    problems.push(Problem::new(
                        "Backend::presence(..) needs broadcasting to join the channels: \
                         add .broadcasting(Broadcasting::pusher(key)) to the Backend",
                    ));
                }
                if !backend.listen_config().is_empty() {
                    problems.push(Problem::new(
                        "Backend::listen(..) needs broadcasting to listen to the channels: \
                         add .broadcasting(Broadcasting::pusher(key)) to the Backend",
                    ));
                }
            }
        }
        #[cfg(feature = "updater")]
        if let Some(updater) = &self.updater {
            #[cfg(feature = "backend")]
            if updater.is_from_backend() && self.backend.is_none() {
                problems.push(Problem::new(
                    "UpdaterConfig::from_backend(..) needs a backend: add App::backend(..)",
                ));
            }
            // It would run without updates, and a log line is easy to miss.
            if let Err(e) = updater.build() {
                problems.push(Problem::new(format!(
                    "the updater can't verify an update: {e}"
                )));
            }
        }
        // The microphone (RFC 0032): macOS needs to be told why.
        if let Some(why) = &self.microphone {
            if why.trim().is_empty() {
                problems.push(Problem::new(
                    "App::microphone(..) needs to say why the app listens: \
                     macOS shows it to the user, and ends a bundled app that records without it",
                ));
            }
            #[cfg(not(feature = "microphone"))]
            problems.push(Problem::new(
                "App::microphone(..) needs elyra's `microphone` feature: \
                 add features = [\"microphone\"] to elyra in Cargo.toml",
            ));
        }
        // Transcribing through the server is done by elyra-ai: without it,
        // the user would find out only after speaking.
        #[cfg(all(feature = "backend", not(feature = "ai")))]
        if self
            .backend
            .as_ref()
            .is_some_and(|b| b.transcription_config().is_some())
        {
            problems.push(Problem::new(
                "Backend::transcription() needs elyra's `ai` feature: \
                 add features = [\"ai\"] to elyra in Cargo.toml",
            ));
        }
        // The diagnostics are saved where the user chooses (RFC 0033).
        #[cfg(not(feature = "system"))]
        if self.diagnostics.is_some() {
            problems.push(Problem::new(
                "App::diagnostics() needs elyra's `system` feature, for the save dialog: \
                 add features = [\"system\"] to elyra in Cargo.toml",
            ));
        }
        #[cfg(feature = "tray")]
        if self.tray.as_ref().is_some_and(|t| t.diagnostics) && self.diagnostics.is_none() {
            problems.push(Problem::new(
                "TrayConfig::diagnostics() needs App::diagnostics(): \
                 without it there's nothing to save",
            ));
        }
        if self.microphone_max_seconds.is_some() && self.microphone.is_none() {
            problems.push(Problem::new(
                "App::microphone_max_seconds(..) without App::microphone(..): nothing records",
            ));
        }
        // Windows wouldn't show the app's notifications (RFC 0030).
        if let Some(e) = self.identifier.as_deref().and_then(crate::app_id::problem) {
            problems.push(Problem::new(e));
        }
        // An icon that can't be read (RFC 0028) would be a blue square.
        if let Some(e) = self.icon.as_ref().and_then(crate::Icon::problem) {
            problems.push(Problem::new(format!("App::icon(..): {e}")));
        }
        if let Some(tray) = &self.tray {
            problems.extend(crate::tray::problems(tray).into_iter().map(Problem::new));
        }
        // A misspelt "auht" would run the command without its auth check.
        for e in self.registry.wiring_problems() {
            problems.push(Problem::new(format!("invalid middleware wiring: {e}")));
        }
        problems
    }

    /// The app's translations, from its `I18nProvider`, which lives in a
    /// provider codegen and `rata check` otherwise never run: registered
    /// into a scratch container (`register` only binds).
    fn translator(&self) -> Option<std::sync::Arc<crate::i18n::Translator>> {
        let mut scratch = Container::new();
        for provider in &self.providers {
            provider.register(&mut scratch);
        }
        scratch.get::<crate::i18n::Translator>()
    }

    /// The TypeScript bindings `rata codegen` writes, `t` / `tc` typed
    /// against `translator`'s keys.
    fn bindings(&self, translator: Option<&crate::i18n::Translator>) -> crate::Result<String> {
        let translations = translator.map(|t| t.codegen_keys()).unwrap_or_default();
        crate::codegen::generate_all(
            &self.registry,
            &self.event_types,
            self.numbers,
            &translations,
        )
        .map_err(Error::Codegen)
    }

    /// What `rata check` (RFC 0036) checks the app by: each command with
    /// its ability, whether it's a read, and who it's granted to; the
    /// frontend's grants and whether a command uses each; the startup
    /// problems; and the bindings codegen would write.
    fn check_shape(&self) -> serde_json::Value {
        use crate::security::ability_matches;
        let granted = |ability: &str| self.abilities.iter().any(|g| ability_matches(g, ability));
        #[cfg(feature = "ai")]
        let assistant = self.assistant.as_ref().map(|a| a.grant());
        #[cfg(not(feature = "ai"))]
        let assistant: Option<&crate::mcp::Mcp> = None;
        let reach = |grant: Option<&crate::mcp::Mcp>, ability: Option<&str>| match (grant, ability)
        {
            (Some(grant), Some(ability)) if grant.grants(ability) => {
                serde_json::json!({ "confirm": grant.needs_confirmation(ability) })
            }
            _ => serde_json::Value::Null,
        };
        let mut commands: Vec<_> = self.registry.commands().collect();
        commands.sort_by_key(|c| c.name());
        let commands: Vec<_> = commands
            .iter()
            .map(|c| {
                let ability = c.ability();
                serde_json::json!({
                    "name": c.name(),
                    "ability": ability,
                    "live": c.live(),
                    "frontend": ability.is_none_or(granted),
                    "assistant": reach(assistant, ability),
                    "mcp": reach(self.mcp.as_ref(), ability),
                })
            })
            .collect();
        let grants: Vec<_> = self
            .abilities
            .iter()
            .map(|g| {
                let used = self
                    .registry
                    .commands()
                    .filter_map(|c| c.ability())
                    .any(|a| ability_matches(g, a));
                serde_json::json!({ "pattern": g, "used": used, "wildcard": g.ends_with('*') })
            })
            .collect();
        // Once: a provider handed a ready translator gives it up registering.
        let translator = self.translator();
        let bindings = match self.bindings(translator.as_deref()) {
            Ok(ts) => serde_json::json!({ "ts": ts }),
            Err(e) => serde_json::json!({ "error": e.to_string() }),
        };
        let untranslated: serde_json::Map<String, serde_json::Value> = translator
            .map(|t| {
                t.available()
                    .into_iter()
                    .map(|locale| {
                        let missing = t.untranslated_framework_words(&locale);
                        (locale, serde_json::json!(missing))
                    })
                    .filter(|(_, missing)| missing.as_array().is_some_and(|m| !m.is_empty()))
                    .collect()
            })
            .unwrap_or_default();
        serde_json::json!({
            "app": self.about.name,
            // The release the Rust side is, for `elyra-versions-differ` (RFC 0057).
            "elyra": env!("CARGO_PKG_VERSION"),
            "commands": commands,
            // Each command's types, for `rata check --backend` (RFC 0040).
            "types": crate::mcp::command_types(&self.registry),
            "grants": grants,
            "assistant": assistant.is_some(),
            "mcp": self.mcp.is_some(),
            // The documents it opens (RFC 0052), for `[[bundle.documents]]`.
            "opens": self.opens,
            // The framework's words each of the app's languages leaves in
            // English (RFC 0056).
            "untranslated": untranslated,
            "problems": self.problems().iter().map(ToString::to_string).collect::<Vec<_>>(),
            "bindings": bindings,
        })
    }

    /// Open the window and run until it closes (staying in the tray, until a
    /// quit: [`App::stay_in_tray`]).
    ///
    /// If `ELYRA_CODEGEN_OUT` is set (as `rata codegen` does), this instead
    /// writes the TypeScript bindings to that path and returns without opening
    /// a window.
    pub fn run(self) -> crate::Result<()> {
        // `rata bundle`: what the `.app` needs to know of how the app runs
        // (RFC 0020: an accessory from launch), and exit. First, before a
        // running copy could be handed the launch.
        if let Some(out) = std::env::var_os("ELYRA_BUNDLE_INSPECT") {
            let json = serde_json::json!({
                "stay_in_tray": self.stay_in_tray,
                // What the installer's uninstaller removes (RFC 0030).
                "app_id": self.app_id(),
                // NSMicrophoneUsageDescription (RFC 0032).
                "microphone": self.microphone,
                // What it opens (RFC 0052), to set beside `[[bundle.documents]]`.
                "opens": self.opens,
            });
            std::fs::write(&out, json.to_string()).map_err(|e| Error::Io(e.to_string()))?;
            return Ok(());
        }

        // `rata check` (RFC 0036): the app's shape, its problems among it,
        // and exit. Before the problems stop the app: they're findings here.
        if let Some(out) = std::env::var_os("ELYRA_CHECK") {
            let json = serde_json::to_string_pretty(&self.check_shape())
                .map_err(|e| Error::Io(e.to_string()))?;
            std::fs::write(&out, json).map_err(|e| Error::Io(e.to_string()))?;
            return Ok(());
        }

        // Every configuration problem at once, before anything starts
        // (RFC 0025): `main` prints them and exits non-zero.
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(Error::Config(Problems(problems)));
        }

        crate::app_id::set(self.app_id());

        // A signal ends the process through the exit hooks (RFC 0053).
        if self.exit_on_signals {
            crate::exit::on_signals();
        }

        // `--mcp`: an MCP client launched us. Like the modes below, checked
        // before single-instance, which would otherwise hand the launch to the
        // running app and exit.
        if std::env::args_os().skip(1).any(|a| a == "--mcp")
            || std::env::var("ELYRA_MCP").as_deref() == Ok("stdio")
        {
            let ended = self.run_mcp();
            crate::exit::run();
            return ended;
        }

        // `rata codegen`: write the bindings and exit.
        if let Some(out) = std::env::var_os("ELYRA_CODEGEN_OUT") {
            let ts = self.bindings(self.translator().as_deref())?;
            std::fs::write(&out, &ts).map_err(|e| Error::Io(e.to_string()))?;
            eprintln!(
                "codegen: wrote {} ({} bytes)",
                std::path::Path::new(&out).display(),
                ts.len()
            );
            return Ok(());
        }

        // `rata mcp inspect`: write the MCP tool catalog and exit.
        if let Some(out) = std::env::var_os("ELYRA_MCP_INSPECT") {
            let mcp = self.mcp.clone().unwrap_or_default();
            let tools = crate::mcp::catalog(&self.registry, &mcp).map_err(Error::Codegen)?;
            let json = serde_json::to_string_pretty(&crate::mcp::inspect_json(&tools))
                .map_err(|e| Error::Io(e.to_string()))?;
            std::fs::write(&out, json).map_err(|e| Error::Io(e.to_string()))?;
            return Ok(());
        }

        // `rata assistant inspect`: the assistant's tools (RFC 0011), or
        // `null` without one, and exit.
        if let Some(out) = std::env::var_os("ELYRA_ASSISTANT_INSPECT") {
            #[cfg(feature = "ai")]
            let json = match &self.assistant {
                Some(assistant) => {
                    let tools = crate::mcp::catalog(&self.registry, assistant.grant())
                        .map_err(Error::Codegen)?;
                    crate::mcp::inspect_json(&tools)
                }
                None => serde_json::Value::Null,
            };
            #[cfg(not(feature = "ai"))]
            let json = serde_json::Value::Null;
            let json = serde_json::to_string_pretty(&json).map_err(|e| Error::Io(e.to_string()))?;
            std::fs::write(&out, json).map_err(|e| Error::Io(e.to_string()))?;
            return Ok(());
        }

        // Migration / seeding modes: do the work, print a summary, and exit
        // without a window (so the CLI can drive app-side migrations + seeders).
        #[cfg(feature = "database")]
        {
            let migrate_mode = std::env::var("ELYRA_MIGRATE").ok();
            let seed_mode = std::env::var("ELYRA_SEED").ok();
            if migrate_mode.is_some() || seed_mode.is_some() {
                return self.run_database_task(migrate_mode.as_deref(), seed_mode.is_some());
            }
        }

        // Single-instance: if a primary is already running, hand it our payload
        // (any deep-link URL from argv) and exit before doing any real work.
        // After the modes above: they do their work and never open a window, so
        // `rata codegen` or `rata migrate` beside `rata dev` isn't a launch.
        if self.single_instance {
            let app_id = self.instance_id();
            // With the documents it was asked to open (RFC 0052), each made
            // absolute here: the running app has another working directory.
            let documents = crate::documents::Documents::new(self.opens.clone(), None);
            let launch = crate::documents::Launch {
                url: self
                    .deep_link
                    .as_deref()
                    .and_then(crate::deeplink::url_in_args),
                files: if self.opens.is_empty() {
                    Vec::new()
                } else {
                    crate::documents::in_args(std::env::args().skip(1), self.deep_link.as_deref())
                        .into_iter()
                        .filter_map(|p| documents.accepts(&p))
                        .collect()
                },
            };
            if crate::instance::notify_primary(&app_id, &launch.payload()) {
                return Ok(());
            }
        }

        // Without the window (RFC 0054), that's all `run` can do.
        #[cfg(not(feature = "gui"))]
        {
            Err(Error::Config(Problems(vec![Problem::new(
                "this build has no window: elyra's `gui` feature is off. Use the \
                 app's headless modes (codegen, migrations, `--mcp`), or App::prepare() \
                 and its Ctx",
            )])))
        }
        #[cfg(feature = "gui")]
        self.run_window()
    }

    /// The event loop and the app's windows: the rest of [`run`](Self::run).
    #[cfg(feature = "gui")]
    fn run_window(self) -> crate::Result<()> {
        // The event loop must be created on the main thread; its proxy lets
        // `Windows` open more windows at runtime.
        let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();

        // The runtime must exist before we build lazy DB pools (sqlx spawns a
        // pool maintenance task) and before `boot`, which may run async setup.
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to build tokio runtime");

        let app_id = self.instance_id();
        let prepared = {
            let _guard = rt.enter();
            let mut app = self;
            app.container.bind(Windows::new(event_loop.create_proxy()));
            // The tray while it runs (RFC 0028).
            #[cfg(feature = "tray")]
            if let Some(config) = &app.tray {
                let proxy = parking_lot::Mutex::new(event_loop.create_proxy());
                app.container
                    .bind(crate::tray::Tray::new(config, move |change| {
                        proxy.lock().send_event(UserEvent::Tray(change)).is_ok()
                    }));
            }

            #[cfg(feature = "database")]
            if let Some(url) = app.db_url.clone() {
                let db =
                    elyra_db::Database::connect_lazy(&url).expect("failed to create database pool");
                let db = if app.capture_changes {
                    db.capture_changes()
                } else {
                    db
                };
                app.container.bind(db);
            }

            app.prepare()
        };

        // `.mcp(..)`: serve MCP to `myapp --mcp` shims while the app runs.
        if let Some(mcp) = prepared.mcp.clone() {
            let server = crate::mcp::McpServer::new(
                prepared.ctx.clone(),
                prepared.registry.clone(),
                mcp,
                prepared.about.name.clone(),
                prepared.about.version.clone(),
            )
            .map_err(Error::Codegen)?;
            match crate::mcp::endpoint::bind(&app_id) {
                Some(endpoint) => {
                    rt.spawn(endpoint.serve(server));
                }
                None => crate::warn!(
                    target: "elyra::mcp",
                    "no MCP endpoint (another instance holds it, or there's no app \
                     dir for its token): `--mcp` will run headless"
                ),
            }
        }

        // A debug build's dev endpoint, for the coding agent working on the
        // app through `rata mcp dev` (RFC 0026).
        #[cfg(debug_assertions)]
        crate::dev::start(&rt, &app_id, event_loop.create_proxy());

        // A click on a notification, also the one that started the app.
        #[cfg(all(feature = "system", target_os = "macos"))]
        {
            let ctx = prepared.ctx.clone();
            crate::notifier::listen(move |about| {
                ctx.get::<crate::notifier::Clicks>().clicked(&ctx, about);
            });
        }

        shell::run(
            rt,
            event_loop,
            prepared.registry,
            prepared.ctx,
            prepared.bus,
            prepared.assets,
            prepared.windows,
            prepared.tray,
            prepared.icon,
            prepared.about,
            prepared.persist_window,
            prepared.shortcuts,
            prepared.menu,
            prepared.single_instance,
            prepared.stay_in_tray,
            prepared.deep_link,
            prepared.csp,
            prepared.policy,
        )
    }

    /// Who the app is to Windows (RFC 0030).
    fn app_id(&self) -> String {
        crate::app_id::of(self.identifier.as_deref(), &self.instance_id())
    }

    /// The name single-instance and the MCP endpoint find a running app by.
    fn instance_id(&self) -> String {
        if !self.about.name.is_empty() {
            self.about.name.clone()
        } else {
            self.windows
                .first()
                .map(|w| w.title.clone())
                .unwrap_or_else(|| "Elyra".to_string())
        }
    }

    /// `myapp --mcp`, the stdio shim (RFC 0003): pipe MCP to the running app
    /// when there is one — its database, live queries and windows — and serve
    /// it headless otherwise. Nothing but MCP may reach stdout; logs go to
    /// stderr.
    fn run_mcp(self) -> crate::Result<()> {
        if self.mcp.is_none() {
            return Err(Error::Io(
                "no MCP tools: call `App::mcp(Mcp::new().allow_abilities([..]))`".into(),
            ));
        }
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| Error::Io(e.to_string()))?;
        let app_id = self.instance_id();
        if let Some(link) = rt.block_on(crate::mcp::endpoint::connect(&app_id)) {
            crate::info!(target: "elyra::mcp", "connected to the running {app_id}");
            let piped = rt.block_on(crate::mcp::endpoint::pipe(
                link,
                tokio::io::stdin(),
                tokio::io::stdout(),
            ));
            // Reading stdin blocks a thread the runtime would wait for.
            rt.shutdown_background();
            return piped.map_err(|e| Error::Io(e.to_string()));
        }
        self.run_mcp_stdio(rt)
    }

    /// Serve MCP over stdio without a window, until the client closes stdin.
    fn run_mcp_stdio(self, rt: tokio::runtime::Runtime) -> crate::Result<()> {
        let _guard = rt.enter();
        #[cfg_attr(not(feature = "database"), allow(unused_mut))]
        let mut app = self;
        // The app's database, or `DATABASE_URL` — as the migrate mode reads it.
        #[cfg(feature = "database")]
        if let Some(url) = app
            .db_url
            .clone()
            .or_else(|| std::env::var("DATABASE_URL").ok())
        {
            let db = elyra_db::Database::connect_lazy(&url)
                .map_err(|e| Error::Io(format!("database: {e}")))?;
            let db = if app.capture_changes {
                db.capture_changes()
            } else {
                db
            };
            app.container.bind(db);
        }
        let prepared = app.prepare();
        let mcp = prepared.mcp.clone().ok_or_else(|| {
            Error::Io("no MCP tools: call `App::mcp(Mcp::new().allow_abilities([..]))`".into())
        })?;
        let server = crate::mcp::McpServer::new(
            prepared.ctx.clone(),
            prepared.registry.clone(),
            mcp,
            prepared.about.name.clone(),
            prepared.about.version.clone(),
        )
        .map_err(Error::Codegen)?;
        rt.block_on(async move {
            let stdin = tokio::io::BufReader::new(tokio::io::stdin());
            server
                .serve(stdin, tokio::io::stdout())
                .await
                .map_err(|e| Error::Io(e.to_string()))
        })
    }

    /// Migrate (`ELYRA_MIGRATE=up|down|status`: the registered Rust migrations
    /// and the SQL files in `ELYRA_MIGRATIONS_DIR`, default `migrations`)
    /// and/or run seeders, then return (no window).
    #[cfg(feature = "database")]
    fn run_database_task(self, migrate: Option<&str>, seed: bool) -> crate::Result<()> {
        let url = self
            .db_url
            .clone()
            .or_else(|| std::env::var("DATABASE_URL").ok())
            .ok_or_else(|| {
                Error::Io("no database configured (App::database or DATABASE_URL)".into())
            })?;

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| Error::Io(e.to_string()))?;

        let migrations = self.migrations;
        let seeders = self.seeders;
        let capture = self.capture_changes;

        rt.block_on(async move {
            let db = elyra_db::Database::connect(&url)
                .await
                .map_err(|e| Error::Io(e.to_string()))?;
            // The tables the migrations make are watched from here on.
            let db = if capture { db.capture_changes() } else { db };
            // The SQL files too, so a rollback can run every migration's own
            // `down` — `rata migrate` passes the project's directory.
            let dir = std::env::var_os("ELYRA_MIGRATIONS_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("migrations"));
            let migrator = db.migrator(dir);

            // Printed, not logged: this is a command-line mode, and `rata
            // migrate` shows what it prints.
            match migrate {
                Some("down") | Some("rollback") => {
                    let rolled = migrator
                        .rollback_all(&migrations, db.driver())
                        .await
                        .map_err(|e| Error::Io(e.to_string()))?;
                    for version in &rolled {
                        println!("  rolled back  {version}");
                    }
                    if rolled.is_empty() {
                        println!("Nothing to roll back.");
                    }
                }
                Some("status") => {
                    let statuses = migrator
                        .status_all(&migrations)
                        .await
                        .map_err(|e| Error::Io(e.to_string()))?;
                    if statuses.is_empty() {
                        println!("No migrations.");
                    }
                    for s in statuses {
                        let state = match s.state {
                            elyra_db::MigrationState::Applied { batch } => {
                                format!("applied (batch {batch})")
                            }
                            elyra_db::MigrationState::Pending => "pending".to_string(),
                        };
                        println!("  [{state:>18}]  {}_{}", s.version, s.name);
                    }
                }
                Some(_) => {
                    let applied = migrator
                        .run_all(&migrations, db.driver())
                        .await
                        .map_err(|e| Error::Io(e.to_string()))?;
                    for version in &applied {
                        println!("  migrated  {version}");
                    }
                    if applied.is_empty() {
                        println!("Nothing to migrate.");
                    }
                }
                None => {}
            }

            if seed {
                for seeder in &seeders {
                    crate::info!(target: "elyra::seed", "seeding {}", seeder.name());
                    seeder
                        .run(&db)
                        .await
                        .map_err(|e| Error::Io(format!("seeder `{}`: {e}", seeder.name())))?;
                }
                if seeders.is_empty() {
                    crate::info!(target: "elyra::seed", "no seeders registered");
                }
            }
            Ok(())
        })
    }

    /// Assemble the app: run every provider's `register`, bind the event bus,
    /// build the context, then run every provider's `boot`. Exposed (hidden) so
    /// tests can exercise wiring without opening a window.
    #[doc(hidden)]
    pub fn prepare(self) -> Prepared {
        // Every configuration problem at once (RFC 0025).
        let problems = self.problems();
        if !problems.is_empty() {
            panic!("{}", Problems(problems));
        }
        let App {
            mut container,
            mut registry,
            providers,
            assets,
            bus,
            dispatcher,
            swaps,
            mut windows,
            tray,
            icon,
            mut about,
            persist_window,
            shortcuts,
            menu,
            single_instance,
            stay_in_tray,
            deep_link,
            exit_hooks,
            exit_on_signals: _,
            opens,
            on_open,
            // Set for the process by `run` (RFC 0030).
            identifier,
            microphone,
            microphone_max_seconds,
            diagnostics,
            csp,
            open_schemes,
            open_paths,
            sidecar_allow,
            capabilities,
            abilities,
            event_types: _,
            numbers,
            max_body,
            csp_disabled,
            mcp,
            #[cfg(feature = "ai")]
            assistant,
            #[cfg(feature = "backend")]
            backend,
            #[cfg(feature = "backend")]
            token_store,
            #[cfg(feature = "updater")]
            updater,
            db_url: _,
            #[cfg(feature = "database")]
                capture_changes: _,
            #[cfg(feature = "database")]
                migrations: _,
            #[cfg(feature = "database")]
                seeders: _,
            #[cfg(feature = "database")]
            live_window,
        } = self;

        // An app that stays in the tray (RFC 0020) starts with the icon only
        // (`problems()` made sure there is one).
        if stay_in_tray {
            for window in &mut windows {
                window.visible = false;
            }
        }

        // A local app gets a strict CSP unless it opted out or set its own.
        let csp = match (csp, csp_disabled) {
            (Some(policy), _) => Some(policy),
            (None, true) => None,
            (None, false) => Some(crate::security::DEFAULT_CSP.to_string()),
        };

        // The inspector's mask (RFC 0014): what the developer turned off, for
        // everything that checks an ability. Empty, and fixed, in a release.
        let mask = crate::inspector::Mask::default();
        // The IPC security policy: a fresh token for this run, the dev-server
        // origin (if any), the capability grants, and the open/sidecar allowlists.
        let policy = crate::security::Policy::new(
            open_schemes,
            open_paths,
            sidecar_allow,
            capabilities,
            abilities,
            max_body,
            mask.clone(),
        )
        .with_bigint(numbers == crate::codegen::NumberPolicy::BigInt);

        // Sensible fallbacks so the dialog is never blank.
        if about.name.is_empty() {
            about.name = windows.first().map(|w| w.title.clone()).unwrap_or_default();
        }

        // Domain events: bound before `register`, so a provider can add listeners
        // in either phase (it holds its listeners behind a lock).
        container.bind_as(dispatcher);

        // Phase 1: every provider binds its services.
        for provider in &providers {
            provider.register(&mut container);
        }

        // The bus is always resolvable from inside commands.
        container.bind(bus.clone());

        // The page's errors (RFC 0033), kept and logged in every app; the
        // diagnostics that include them, when the app asked.
        crate::diagnostics::started();
        container.bind(crate::diagnostics::PageErrors::default());
        // The menu's items as they are now (RFC 0055), changed by the page or
        // by Rust; the window's loop applies each change.
        container.bind(crate::menu::AppMenu::new(menu.as_ref()));
        // The documents the OS hands the app (RFC 0052), waiting for the page.
        if !opens.is_empty() {
            container.bind(crate::documents::Documents::new(opens, on_open));
        }
        if let Some(mut setup) = diagnostics {
            setup.name = about.name.clone();
            setup.version = about.version.clone();
            setup.identifier = crate::app_id::of(identifier.as_deref(), &about.name);
            container.bind(setup);
        }

        // The app's assistant (RFC 0011), attached to the commands below.
        #[cfg(feature = "ai")]
        if let Some(assistant) = assistant {
            container.bind(crate::assistant::Assistants::new(assistant));
        }

        // A small persistent settings store, keyed by the app's About name.
        container.bind(crate::store::Store::open(&about.name));

        // Commands can consult the policy (e.g. before handing a path to the OS).
        container.bind(policy.clone());
        container.bind(mask.clone());
        #[cfg(debug_assertions)]
        container.bind(crate::inspector::Calls::default());
        // The frames that are open (RFC 0034), for `rata mcp dev`.
        #[cfg(debug_assertions)]
        container.bind(crate::matrix::Open::default());
        // What the developer pointed at (RFC 0035), for `rata mcp dev`.
        #[cfg(debug_assertions)]
        container.bind(crate::point::Tasks::default());
        // The Theme Studio's draft (RFC 0037), for every window.
        #[cfg(debug_assertions)]
        container.bind(crate::theme::Drafts::default());

        // The HTTP client (RFC 0005); `App::swap(Http::fake(..))` replaces it.
        #[cfg(feature = "http")]
        container.bind(crate::http::Http::new());

        // Sidecar process manager (streams output on the `elyra:sidecar` channel).
        #[cfg(feature = "sidecar")]
        container.bind(crate::sidecar::Sidecar::new(bus.clone()));

        // Live queries: the subscriptions, resolvable for `ctx.invalidate`.
        #[cfg(feature = "database")]
        container.bind(crate::live::LiveRegistry::new(
            bus.clone(),
            live_window,
            crate::live::DEFAULT_LIMIT,
        ));

        // Notifications in the OS (`system::notify`, RFC 0008), unless a
        // provider bound its own.
        if container.get::<crate::notifier::Notifier>().is_none() {
            container.bind(crate::notifier::Notifier::system());
        }
        container.bind(crate::notifier::Clicks::default());
        // Whether a window of the app has focus: kept by the event loop.
        if container.get::<crate::window::Focus>().is_none() {
            container.bind(crate::window::Focus::default());
        }

        // The microphone (RFC 0032), unless a provider bound one.
        #[cfg(feature = "microphone")]
        if microphone.is_some() && container.get::<crate::microphone::Microphone>().is_none() {
            let mut mic = crate::microphone::Microphone::system();
            if let Some(seconds) = microphone_max_seconds {
                mic = mic.max_seconds(seconds);
            }
            container.bind(mic);
        }
        #[cfg(not(feature = "microphone"))]
        let _ = (&microphone, microphone_max_seconds);

        // `App::swap` last: replacements (fakes, mostly) win over what providers
        // *and* the framework bound above.
        for swap in swaps {
            swap(&mut container);
        }

        // Recordings go to the app's own cache folder.
        if let Some(mic) = container.get::<crate::microphone::Microphone>() {
            mic.for_app(&about.name);
        }

        // The backend sends through whichever `Http` won — a test's fake too —
        // and signing in keeps its token in the keychain (or the given store).
        #[cfg(feature = "backend")]
        if let Some(backend) = backend {
            let http = container
                .get::<crate::http::Http>()
                .map(|h| (*h).clone())
                .unwrap_or_default();
            #[cfg(feature = "database")]
            let probe = http.clone();
            let backend = backend.with_http(http);
            // Uploads and downloads while they run (RFC 0009).
            let transfers = crate::transfers::Transfers::new(Some(bus.clone()));
            container.bind(transfers.clone());
            let backend = backend.with_transfers(transfers.clone());
            // Files edited in their own apps (RFC 0038), in the app's folder.
            #[cfg(feature = "system")]
            let editings = crate::editing::Editings::new(
                backend
                    .editing_folder_config()
                    .map(std::path::Path::to_path_buf)
                    .or_else(|| {
                        crate::winstate::app_dir(&about.name).map(|dir| dir.join("editing"))
                    }),
                Some(bus.clone()),
            );
            #[cfg(feature = "system")]
            container.bind(editings.clone());
            #[cfg(feature = "system")]
            let backend = backend.with_editings(editings.clone());
            // Writes shown before the server answers (RFC 0039), on
            // `elyra:pending`.
            backend.publish_pending_on(bus.clone());
            // Working offline (RFC 0007): the copy lives in the app's database.
            #[cfg(feature = "database")]
            let backend = match backend.offline_config().cloned() {
                Some(mut config) => {
                    // Queued uploads keep their copies in the app's own folder.
                    if config.upload_folder.is_none() {
                        config.upload_folder = crate::winstate::app_dir(&about.name)
                            .map(|dir| dir.join("elyra-outbox-files"));
                    }
                    let db = container.get::<elyra_db::Database>().expect(
                        "Backend::offline() needs a Database: add App::database(..) or bind one",
                    );
                    let offline = crate::offline::Offline::new(
                        db,
                        config,
                        probe,
                        backend.shared_base(),
                        Some(bus.clone()),
                        backend.unplugged().clone(),
                    );
                    // Back online, everything read from the backend re-runs.
                    if let Some(live) = container.get::<crate::live::LiveRegistry>() {
                        offline.on_back(move |tops| {
                            for top in tops {
                                live.invalidate(top);
                            }
                        });
                    }
                    let outbox = crate::offline::Outbox::new(offline.clone());
                    // Cancelling a queued upload takes it out of the outbox.
                    let discarding = outbox.clone();
                    transfers.on_discard(move |id| {
                        let outbox = discarding.clone();
                        tokio::spawn(async move {
                            let _ = outbox.discard(id).await;
                        });
                    });
                    container.bind(outbox);
                    backend.with_offline(offline)
                }
                None => backend,
            };
            let store = token_store
                .unwrap_or_else(|| Arc::new(crate::auth::KeychainTokens::new(about.name.clone())));
            let auth =
                crate::auth::Auth::new(backend.clone(), store, &about.name, Some(bus.clone()));
            // A save is sent as the user it was opened as, and the files are
            // looked at once a second from the start.
            #[cfg(feature = "system")]
            {
                editings.tokens_from(auth.token_source());
                editings.start(&backend);
            }
            // A write to a resource re-runs the live queries that read it,
            // and a switch to another identity everything that read the
            // backend.
            #[cfg(feature = "database")]
            if let Some(live) = container.get::<crate::live::LiveRegistry>() {
                let switched = live.clone();
                backend.on_write(move |key| live.invalidate(key));
                auth.watch(move |change| {
                    if change == crate::auth::Change::Switched {
                        switched.invalidate(crate::backend::ALL_KEY);
                    }
                });
            }
            // What the signed-in user may do, by Laravel (RFC 0010): read at
            // sign-in, forgotten at sign-out.
            let abilities = backend.abilities_config().map(|route| {
                let abilities = crate::abilities::Abilities::new(
                    backend.clone(),
                    route.to_owned(),
                    Some(bus.clone()),
                )
                .masked_by(mask.clone());
                let watching = abilities.clone();
                auth.watch(move |change| match change {
                    crate::auth::Change::SignedIn => watching.spawn_refresh(),
                    // Another user or workspace: not a moment with the last
                    // one's abilities.
                    crate::auth::Change::Switched => {
                        watching.forget();
                        watching.spawn_refresh();
                    }
                    crate::auth::Change::SignedOut => watching.forget(),
                });
                // A change re-runs the live queries that asked, and the
                // connection coming back reads it again.
                #[cfg(feature = "database")]
                if let Some(live) = container.get::<crate::live::LiveRegistry>() {
                    abilities.on_change(move || live.invalidate(crate::abilities::LIVE_KEY));
                }
                #[cfg(feature = "database")]
                if let Some(offline) = backend.offline_handle() {
                    let reading = abilities.clone();
                    offline.on_back(move |_| reading.spawn_refresh());
                }
                container.bind(abilities.clone());
                abilities
            });
            // A list's saved views on the server (RFC 0076): another user's
            // copies are forgotten when they go.
            if let Some(route) = backend.views_config() {
                let views = crate::views::Views::new(
                    backend.clone(),
                    route.to_owned(),
                    container.get::<crate::store::Store>(),
                );
                let forgetting = views.clone();
                auth.watch(move |change| {
                    if change != crate::auth::Change::SignedIn {
                        forgetting.forget();
                    }
                });
                container.bind(views);
            }
            // Laravel's notifications (RFC 0008) arrive through broadcasting:
            // without it, none would.
            let notifications = backend.notifications_config().cloned().map(|config| {
                let notifications =
                    crate::notifications::Notifications::new(config, Some(bus.clone()));
                let counted = notifications.clone();
                // A switch is another user's list: read again once the
                // broadcaster reconnects.
                auth.watch(move |change| {
                    if change != crate::auth::Change::SignedIn {
                        counted.signed_out();
                    }
                });
                container.bind(notifications.clone());
                notifications
            });
            // Who else has a record open (RFC 0015), through broadcasting.
            let presence = (!backend.presence_config().is_empty()).then(|| {
                let presence = crate::presence::Presence::new(
                    backend.presence_config().to_vec(),
                    Some(bus.clone()),
                );
                container.bind(presence.clone());
                presence
            });
            // Private channels a window listens to (RFC 0023), through
            // broadcasting.
            let listening = (!backend.listen_config().is_empty()).then(|| {
                let listening = crate::listening::Listening::new(
                    backend.listen_config().to_vec(),
                    Some(bus.clone()),
                );
                container.bind(listening.clone());
                listening
            });
            // Laravel's broadcasting (RFC 0006): listen while signed in.
            if let Some((config, follows, user_follows)) = backend.broadcasting_config() {
                let broadcaster = crate::broadcasting::Broadcaster::new(
                    config,
                    follows,
                    user_follows,
                    notifications,
                    abilities,
                    presence,
                    listening,
                    backend.clone(),
                    Some(bus.clone()),
                );
                let listening = broadcaster.clone();
                auth.watch(move |change| match change {
                    crate::auth::Change::SignedIn => listening.start(),
                    // The new token, and the channels named from the new user.
                    crate::auth::Change::Switched => listening.restart(),
                    crate::auth::Change::SignedOut => listening.stop(),
                });
                container.bind(broadcaster);
            }
            container.bind(backend);
            container.bind(auth);
        }

        // Build the update runtime and bind it so the shell can drive it:
        // after the backend, which an update from the backend asks (RFC 0024).
        #[cfg(feature = "updater")]
        if let Some(cfg) = updater {
            match crate::updater::UpdaterRuntime::new(&cfg, Some(bus.clone())) {
                Ok(rt) => {
                    #[cfg(feature = "backend")]
                    let rt = if cfg.is_from_backend() {
                        let backend = container.get::<crate::backend::Backend>().expect(
                            "UpdaterConfig::from_backend(..) needs a backend: add App::backend(..)",
                        );
                        // A sign-in, a switch to another server or a
                        // sign-out: check (or stop offering) shortly.
                        let wake = rt.waker();
                        if let Some(auth) = container.get::<crate::auth::Auth>() {
                            auth.watch(move |_| wake.notify_one());
                        }
                        rt.with_backend(&cfg, (*backend).clone())
                    } else {
                        rt
                    };
                    container.bind(rt);
                }
                Err(e) => crate::error!(
                    target: "elyra::updater",
                    "invalid config ({e}); the update flow is disabled"
                ),
            }
        }

        let ctx = Ctx::new(Arc::new(container));
        // The app's exit hooks (RFC 0053), each with its `Ctx`.
        for hook in exit_hooks {
            let ctx = ctx.clone();
            crate::exit::on_exit(move || hook(&ctx));
        }

        // Working offline: the outbox sends what the last run left behind.
        #[cfg(all(feature = "backend", feature = "database"))]
        if let Some(offline) = ctx
            .try_get::<crate::backend::Backend>()
            .and_then(|b| b.offline_handle().cloned())
        {
            offline.attach(&ctx);
        }

        #[cfg(feature = "backend")]
        if let Some(notifications) = ctx.try_get::<crate::notifications::Notifications>() {
            notifications.attach(&ctx);
        }

        // A user still signed in from the last run: their abilities, now.
        #[cfg(feature = "backend")]
        if let Some(abilities) = ctx.try_get::<crate::abilities::Abilities>() {
            if ctx
                .try_get::<crate::auth::Auth>()
                .is_some_and(|auth| auth.is_signed_in())
            {
                abilities.spawn_refresh();
            }
        }

        // A user still signed in from the last run starts listening now.
        #[cfg(feature = "backend")]
        if let Some(broadcaster) = ctx.try_get::<crate::broadcasting::Broadcaster>() {
            broadcaster.attach(&ctx);
            if ctx
                .try_get::<crate::auth::Auth>()
                .is_some_and(|auth| auth.is_signed_in())
            {
                broadcaster.start();
            }
        }

        // Phase 2: boot with a fully populated context.
        for provider in &providers {
            provider.boot(&ctx);
        }

        // A durable queue delivers what the last run left behind only now, once
        // every provider has booted — so a handler registered by a provider that
        // booted after `QueueProvider` is in place when its jobs arrive.
        if let Some(queue) = ctx.try_get::<crate::queue::Queue>() {
            queue.recover();
        }

        // Fail loudly on an unknown middleware name: the alternative is a
        // command that silently runs without, say, its auth check.
        if let Err(e) = registry.finalize() {
            panic!("invalid middleware wiring: {e}");
        }
        let registry = Arc::new(registry);

        // The assistant's tools are the commands' catalog.
        #[cfg(feature = "ai")]
        if let Some(assistants) = ctx.try_get::<crate::assistant::Assistants>() {
            if let Err(e) = assistants.attach(&ctx, registry.clone()) {
                panic!("invalid assistant: {e}");
            }
        }

        // Live queries re-run commands, and follow the database's changes.
        #[cfg(feature = "database")]
        if let Some(live) = ctx.try_get::<crate::live::LiveRegistry>() {
            live.attach(&ctx, registry.clone());
            if let Some(db) = ctx.try_get::<elyra_db::Database>() {
                live.watch(&db);
            }
        }

        Prepared {
            ctx,
            policy,
            registry,
            bus,
            assets,
            windows,
            tray,
            icon,
            about,
            persist_window,
            shortcuts,
            menu,
            single_instance,
            stay_in_tray,
            deep_link,
            csp,
            mcp,
        }
    }
}

#[cfg(all(test, feature = "database"))]
mod tests {
    use super::*;
    use crate::seeder::{BoxSeed, Seeder};

    struct Named(&'static str);

    impl Seeder for Named {
        fn name(&self) -> &str {
            self.0
        }
        fn run<'a>(&'a self, _db: &'a elyra_db::Database) -> BoxSeed<'a> {
            Box::pin(async { Ok(()) })
        }
    }

    #[test]
    fn seeders_join_the_ones_registered_singly_in_order() {
        let app = App::new()
            .seeder(Named("first"))
            .seeders(vec![Box::new(Named("second")), Box::new(Named("third"))])
            .seeder(Named("fourth"));
        let names: Vec<&str> = app.seeders.iter().map(|s| s.name()).collect();
        assert_eq!(names, ["first", "second", "third", "fourth"]);
    }
}
