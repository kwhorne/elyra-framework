//! Commands and the dispatch registry.
//!
//! A [`Command`] is the compiled equivalent of a Laravel controller action.
//! `#[command]` generates the [`Command`] impl; [`CommandRegistry`] is the
//! router, and `dispatch` is where the middleware pipeline will live (M3).

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::middleware::{CommandRequest, Middleware, Next};
use crate::{Ctx, Error, Result};

/// A boxed, `Send` future — the return of every command invocation.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A command's type signature, collected for codegen (M2).
///
/// `#[command]` builds this from the function's argument names/types and return
/// type via [`specta::Type`]. Every argument and return type must therefore
/// implement `specta::Type`.
pub struct CommandSig {
    pub name: &'static str,
    pub args: Vec<(&'static str, specta::datatype::DataType)>,
    pub ret: specta::datatype::DataType,
}

/// A dispatchable command. Implemented by `#[command]`.
///
/// `args` is the raw MessagePack body of the request (a compact array of the
/// call arguments). The returned bytes are the MessagePack-encoded result.
pub trait Command: Send + Sync {
    /// The routing name, e.g. `"greet"`.
    fn name(&self) -> &'static str;

    /// The ability the **frontend** must hold to call this command, declared as
    /// `#[command(can = "posts.delete")]`.
    ///
    /// `None` — the default — means the blanket
    /// [`Capability::Commands`](crate::security::Capability::Commands) grant is
    /// enough. A declared ability is denied by default: the app must grant it
    /// with `App::allow_ability`. Rust-side dispatch is never gated by this;
    /// it is a limit on what a script in the webview can reach.
    fn ability(&self) -> Option<&'static str> {
        None
    }

    /// What the command does, from its doc comment — an MCP tool's
    /// description, for one. Empty when it has none.
    fn description(&self) -> &'static str {
        ""
    }

    /// Whether the frontend may subscribe to this command's result —
    /// `#[command(live)]`. Elyra then re-runs it when the data it read changes
    /// (see [`crate::live`]), so it must only read.
    fn live(&self) -> bool {
        false
    }

    /// Where the record this command touches is in the app, from
    /// `#[command(link = "/customers/{id}")]`: `{name}` is an argument and
    /// `{result.id}` a field of the result. The assistant's panel links a
    /// step to it (RFC 0013). `None`, the default, is no link.
    ///
    /// A placeholder that's neither an argument nor `result.<field>` doesn't
    /// compile:
    ///
    /// ```compile_fail
    /// use elyra::{command, Ctx};
    ///
    /// #[command(link = "/customers/{customer_id}")]
    /// async fn customers_show(_ctx: Ctx, id: i64) -> i64 {
    ///     id
    /// }
    /// ```
    ///
    /// ```
    /// use elyra::{command, Ctx};
    ///
    /// #[command(link = "/customers/{id}")]
    /// async fn customers_show(_ctx: Ctx, id: i64) -> i64 {
    ///     id
    /// }
    /// ```
    fn link(&self) -> Option<&'static str> {
        None
    }

    /// Named middleware this command runs through, in order, from
    /// `#[command(middleware = ["auth", "audit"])]`. Each name is an alias or a
    /// group registered with `App::middleware_alias` / `App::middleware_group`;
    /// they run inside the global middleware, outermost first.
    fn middleware(&self) -> &'static [&'static str] {
        &[]
    }

    /// Decode `args`, run the handler, encode the result.
    fn call<'a>(&'a self, ctx: Ctx, args: &'a [u8]) -> BoxFuture<'a, Result<Vec<u8>>>;

    /// The command's type signature, registering referenced types into `types`.
    fn signature(&self, types: &mut specta::Types) -> CommandSig;
}

/// A resolved middleware chain: the global stack, then a command's own.
pub(crate) type Chain = Arc<[Arc<dyn Middleware>]>;

/// Routes command names to their [`Command`] implementations, through the
/// middleware pipeline.
#[derive(Default)]
pub struct CommandRegistry {
    commands: HashMap<&'static str, Box<dyn Command>>,
    middleware: Vec<Arc<dyn Middleware>>,
    /// Named middleware a command can ask for (`App::middleware_alias`).
    aliases: HashMap<String, Arc<dyn Middleware>>,
    /// Named lists of aliases or other groups (`App::middleware_group`).
    groups: HashMap<String, Vec<String>>,
    /// Chains resolved once by [`finalize`](CommandRegistry::finalize).
    chains: HashMap<&'static str, Chain>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a single command.
    pub fn register(&mut self, cmd: Box<dyn Command>) {
        self.commands.insert(cmd.name(), cmd);
    }

    /// Register everything produced by `commands![...]`.
    pub fn extend(&mut self, cmds: Vec<Box<dyn Command>>) {
        for cmd in cmds {
            self.register(cmd);
        }
    }

    /// Append a middleware to the pipeline. Runs in registration order, outermost
    /// first (like Laravel: the first added wraps all the rest).
    pub fn add_middleware(&mut self, mw: Arc<dyn Middleware>) {
        self.middleware.push(mw);
    }

    /// Register a named middleware that commands can ask for.
    pub fn alias_middleware(&mut self, name: impl Into<String>, mw: Arc<dyn Middleware>) {
        self.aliases.insert(name.into(), mw);
    }

    /// Register a named group of aliases (or other groups).
    pub fn middleware_group(&mut self, name: impl Into<String>, members: Vec<String>) {
        self.groups.insert(name.into(), members);
    }

    /// Expand one name (alias or group) onto `out`, skipping names already in
    /// the chain and refusing group cycles.
    fn expand(
        &self,
        command: &str,
        name: &str,
        stack: &mut Vec<String>,
        seen: &mut Vec<String>,
        out: &mut Vec<Arc<dyn Middleware>>,
    ) -> std::result::Result<(), String> {
        if let Some(mw) = self.aliases.get(name) {
            if !seen.iter().any(|s| s == name) {
                seen.push(name.to_owned());
                out.push(mw.clone());
            }
            return Ok(());
        }
        let Some(members) = self.groups.get(name) else {
            return Err(format!(
                "command `{command}` uses middleware `{name}`, which is not registered \
                 (App::middleware_alias or App::middleware_group)"
            ));
        };
        if stack.iter().any(|s| s == name) {
            stack.push(name.to_owned());
            return Err(format!("middleware group cycle: {}", stack.join(" -> ")));
        }
        stack.push(name.to_owned());
        for member in members {
            self.expand(command, member, stack, seen, out)?;
        }
        stack.pop();
        Ok(())
    }

    /// The full chain for `name`: the global stack, then the command's own.
    fn resolve(&self, name: &str) -> std::result::Result<Chain, String> {
        let mut chain = self.middleware.clone();
        if let Some(cmd) = self.commands.get(name) {
            let mut seen = Vec::new();
            for mw in cmd.middleware() {
                self.expand(name, mw, &mut Vec::new(), &mut seen, &mut chain)?;
            }
        }
        Ok(chain.into())
    }

    /// What [`finalize`](Self::finalize) would fail on, for every command
    /// (RFC 0025): one message each, naming the command.
    pub(crate) fn wiring_problems(&self) -> Vec<String> {
        let mut names: Vec<&'static str> = self.commands.keys().copied().collect();
        names.sort_unstable();
        names
            .into_iter()
            .filter_map(|name| self.resolve(name).err())
            .collect()
    }

    /// Resolve every command's chain once, failing on an unknown middleware
    /// name. Called when the app starts, so a misspelt `"auht"` stops the app
    /// instead of silently running the command without its middleware.
    pub fn finalize(&mut self) -> std::result::Result<(), String> {
        let mut chains = HashMap::new();
        let mut names: Vec<&'static str> = self.commands.keys().copied().collect();
        names.sort_unstable();
        for name in names {
            chains.insert(name, self.resolve(name)?);
        }
        self.chains = chains;
        Ok(())
    }

    /// Dispatch `name` through the middleware pipeline, then the command.
    pub async fn dispatch(self: Arc<Self>, ctx: Ctx, name: &str, args: &[u8]) -> Result<Vec<u8>> {
        self.dispatch_from(ctx, name, args, crate::middleware::Origin::Frontend)
            .await
    }

    /// [`dispatch`](Self::dispatch), saying who's calling — the request's
    /// [`Origin`](crate::middleware::Origin), which middleware can see.
    pub async fn dispatch_from(
        self: Arc<Self>,
        ctx: Ctx,
        name: &str,
        args: &[u8],
        origin: crate::middleware::Origin,
    ) -> Result<Vec<u8>> {
        self.dispatch_in(ctx, name, args, origin, None).await
    }

    /// [`dispatch_from`](Self::dispatch_from), from window `window` (its
    /// label, RFC 0016), which middleware sees as
    /// [`CommandRequest::window`].
    pub async fn dispatch_in(
        self: Arc<Self>,
        ctx: Ctx,
        name: &str,
        args: &[u8],
        origin: crate::middleware::Origin,
        window: Option<String>,
    ) -> Result<Vec<u8>> {
        // The cached chain when finalized; otherwise resolve now — never skip a
        // middleware because a registry was used without `finalize`.
        let chain = match self.chains.get(name) {
            Some(chain) => chain.clone(),
            None => self.resolve(name).map_err(Error::Command)?,
        };
        let req = CommandRequest {
            name: name.to_owned(),
            args: args.to_vec(),
            origin,
            window,
        };
        // A record's history (RFC 0089): the command's writes are the
        // signed-in user's.
        #[cfg(feature = "database")]
        {
            let actor = history_actor(&ctx);
            crate::db::history::acting(actor, Next::new(self, chain).run(ctx, req)).await
        }
        #[cfg(not(feature = "database"))]
        Next::new(self, chain).run(ctx, req).await
    }

    /// The pipeline terminal: resolve and invoke the command itself.
    pub(crate) async fn invoke(&self, ctx: Ctx, name: &str, args: &[u8]) -> Result<Vec<u8>> {
        let cmd = self
            .commands
            .get(name)
            .ok_or_else(|| Error::UnknownCommand(name.to_string()))?;
        cmd.call(ctx, args).await
    }

    /// Whether `name` is registered and declared `#[command(live)]`.
    pub fn is_live(&self, name: &str) -> bool {
        self.commands.get(name).is_some_and(|c| c.live())
    }

    /// The ability `name` declares, if it is registered and declares one.
    ///
    /// An unregistered name yields `None` and falls through to dispatch, which
    /// answers with `UnknownCommand` — the shell must not turn a typo into an
    /// authorization error.
    pub(crate) fn ability_of(&self, name: &str) -> Option<&'static str> {
        self.commands.get(name).and_then(|cmd| cmd.ability())
    }

    /// The abilities only commands that may write need: what a read-only
    /// window's `can` says no to (RFC 0041).
    pub(crate) fn write_only_abilities(&self) -> Vec<String> {
        let read: std::collections::HashSet<&str> = self
            .commands
            .values()
            .filter(|c| c.live())
            .filter_map(|c| c.ability())
            .collect();
        let mut out: Vec<String> = self
            .commands
            .values()
            .filter(|c| !c.live())
            .filter_map(|c| c.ability())
            .filter(|a| !read.contains(a))
            .map(str::to_owned)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// The link `name` declares, if it is registered and declares one.
    #[cfg(feature = "ai")]
    pub(crate) fn link_of(&self, name: &str) -> Option<&'static str> {
        self.commands.get(name).and_then(|cmd| cmd.link())
    }

    /// All registered command names.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.commands.keys().copied()
    }

    /// All registered commands (used by the M2 codegen).
    pub fn commands(&self) -> impl Iterator<Item = &dyn Command> + '_ {
        self.commands.values().map(|boxed| boxed.as_ref())
    }
}

/// Who a command's writes are by, for a record's history (RFC 0089): the
/// signed-in user (`id`, and `name` or else `email`), when there's one.
#[cfg(feature = "database")]
fn history_actor(ctx: &Ctx) -> Option<crate::db::history::Actor> {
    #[cfg(feature = "backend")]
    if let Some(auth) = ctx.try_get::<crate::auth::Auth>() {
        let user = auth.state().user?;
        let id = user.get("id").map(|v| match v {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        });
        let name = user
            .get("name")
            .and_then(|v| v.as_str())
            .or_else(|| user.get("email").and_then(|v| v.as_str()))?
            .to_owned();
        return Some(crate::db::history::Actor { id, name });
    }
    #[cfg(not(feature = "backend"))]
    let _ = ctx;
    None
}
