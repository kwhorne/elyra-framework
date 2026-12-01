//! # elyra-db
//!
//! Database drivers and the migration engine for Elyra, kept in a GUI-free
//! crate so the CLL (`rata migrate`) and the framework can both use it.
//!
//! One [`Database`] abstraction spans SQLite, MySQL, and Postgres via sqlx's
//! `Any` driver — the backend is chosen by the URL scheme (`sqlite:`, `mysql:`,
//! `postgres:`). Bind it into the container and resolve it in commands:
//!
//! ```ignore
//! #[command]
//! async fn todos(ctx: Ctx) -> Vec<Todo> {
//!     let db = ctx.get::<Database>();
//!     sqlx::query_as::<_, Todo>("SELECT * FROM todos").fetch_all(db.pool()).await.unwrap()
//! }
//! ```

use std::path::PathBuf;
use std::time::Duration;

use sqlx::any::AnyPoolOptions;
use sqlx::AnyPool;

mod capture;
pub mod cast;
pub mod comments;
mod error;
pub mod factory;
pub mod filter;
pub mod history;
pub mod live;
mod migrate;
pub mod model;
pub mod reminders;
pub mod schema;

pub use capture::CaptureStatus;
pub use error::{Error, Result};
pub use factory::{Factory, FactoryBuilder};
pub use migrate::{Migration, MigrationState, MigrationStatus, Migrator, RustMigration};
pub use model::{Group, Page};
pub use model::{
    KeyFromRow, KeyPart, Model, ModelKey, Persist, Pivot, PivotRow, Query, SyncChanges, Value,
};
pub use schema::{Schema, Table};

// Re-export sqlx so app crates can write queries without a direct dependency.
pub use serde_json;
pub use sqlx;

/// Build a `sqlite:` connection URL for a filesystem path, portably.
///
/// `format!("sqlite://{}", path.display())` looks obvious and is wrong on
/// Windows: the result (`sqlite://C:\Users\me\app.db`) has a drive colon and
/// backslashes where the URL grammar expects an authority and forward slashes, so
/// SQLite reports `unable to open database file`. This normalizes the separators
/// and uses the three-slash (absolute-path) form that works on every platform.
///
/// ```
/// # use std::path::Path;
/// let url = elyra_db::sqlite_url(Path::new("/tmp/app.db"));
/// assert_eq!(url, "sqlite:///tmp/app.db?mode=rwc");
/// ```
///
/// Adds `?mode=rwc` so the file is created when missing; use
/// [`sqlite_url_opts`] to opt out.
pub fn sqlite_url(path: impl AsRef<std::path::Path>) -> String {
    sqlite_url_opts(path, true)
}

/// Like [`sqlite_url`], but chooses whether to create the file
/// (`?mode=rwc`). `false` opens read/write without creating.
pub fn sqlite_url_opts(path: impl AsRef<std::path::Path>, create: bool) -> String {
    let normalized = path.as_ref().display().to_string().replace('\\', "/");
    let query = if create { "?mode=rwc" } else { "" };
    format!("sqlite:///{}{}", normalized.trim_start_matches('/'), query)
}

/// Which backend a connection targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Driver {
    Sqlite,
    MySql,
    Postgres,
}

impl Driver {
    /// Detect the driver from a connection URL's scheme.
    pub fn from_url(url: &str) -> Option<Driver> {
        let scheme = url.split(':').next().unwrap_or("");
        match scheme {
            "sqlite" => Some(Driver::Sqlite),
            "mysql" | "mariadb" => Some(Driver::MySql),
            "postgres" | "postgresql" => Some(Driver::Postgres),
            _ => None,
        }
    }
}

/// A database handle: a connection pool plus the detected driver. Cheap to clone
/// (the pool is `Arc`-backed) and `Send + Sync`, so it lives in the container.
#[derive(Clone)]
pub struct Database {
    pool: AnyPool,
    driver: Driver,
    /// What changed, for live queries — shared by every clone.
    changes: std::sync::Arc<live::ChangeHub>,
    /// Change capture (RFC 0043) — shared by every clone.
    capture: std::sync::Arc<capture::Capture>,
    /// Whether `_elyra_history` is there (RFC 0089) — shared by every clone.
    pub(crate) history_ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Whether `_elyra_comments` is known to exist (RFC 0092).
    pub(crate) comments_ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(crate) reminders_ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Pool tuning. Defaults are explicit rather than sqlx's, because a desktop app
/// wants a small pool and a *bounded* wait instead of hanging on acquire.
#[derive(Debug, Clone)]
pub struct DatabaseOptions {
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout: Duration,
    pub idle_timeout: Option<Duration>,
    pub max_lifetime: Option<Duration>,
}

impl Default for DatabaseOptions {
    fn default() -> Self {
        Self {
            max_connections: 5,
            min_connections: 0,
            acquire_timeout: Duration::from_secs(10),
            idle_timeout: Some(Duration::from_secs(600)),
            max_lifetime: Some(Duration::from_secs(1800)),
        }
    }
}

impl DatabaseOptions {
    pub fn max_connections(mut self, n: u32) -> Self {
        self.max_connections = n.max(1);
        self
    }

    pub fn acquire_timeout(mut self, timeout: Duration) -> Self {
        self.acquire_timeout = timeout;
        self
    }

    fn apply(&self, driver: Driver) -> AnyPoolOptions {
        let mut options = AnyPoolOptions::new()
            .max_connections(self.max_connections)
            .min_connections(self.min_connections)
            .acquire_timeout(self.acquire_timeout);
        options = options.idle_timeout(self.idle_timeout);
        options = options.max_lifetime(self.max_lifetime);
        // On every connection the pool opens, a lazy pool's too: they were
        // set once, on an eager pool's first connection, so an app's own
        // database (opened lazily) was never put in WAL, and its readers
        // blocked its writers.
        if driver == Driver::Sqlite {
            options = options.after_connect(|conn, _meta| {
                Box::pin(async move {
                    for pragma in SQLITE_PRAGMAS {
                        let _ = sqlx::raw_sql(sqlx::AssertSqlSafe(*pragma))
                            .execute(&mut *conn)
                            .await;
                    }
                    Ok(())
                })
            });
        }
        options
    }
}

/// What every SQLite connection is set to, so the UI thread and background
/// jobs can share the file: WAL (the file's, kept once set), and a busy
/// timeout and foreign keys (each connection's; sqlx's defaults too, said
/// here rather than relied on).
const SQLITE_PRAGMAS: &[&str] = &[
    "PRAGMA journal_mode = WAL",
    "PRAGMA busy_timeout = 5000",
    "PRAGMA foreign_keys = ON",
];

impl Database {
    /// Connect eagerly (opens a connection now). Use from async contexts / the CLI.
    pub async fn connect(url: &str) -> Result<Self> {
        Self::connect_with(url, DatabaseOptions::default()).await
    }

    /// Connect eagerly with explicit pool options.
    pub async fn connect_with(url: &str, options: DatabaseOptions) -> Result<Self> {
        // Idempotent: safe to call on every connect.
        sqlx::any::install_default_drivers();
        let driver = Driver::from_url(url).ok_or_else(|| Error::UnknownDriver(url.to_owned()))?;
        let pool = options.apply(driver).connect(url).await?;
        Ok(Self::with_pool(pool, driver, url))
    }

    /// Build the pool without connecting; connections open on first use. Safe to
    /// call during app setup (no query issued yet).
    pub fn connect_lazy(url: &str) -> Result<Self> {
        Self::connect_lazy_with(url, DatabaseOptions::default())
    }

    /// Lazy connect with explicit pool options.
    pub fn connect_lazy_with(url: &str, options: DatabaseOptions) -> Result<Self> {
        sqlx::any::install_default_drivers();
        let driver = Driver::from_url(url).ok_or_else(|| Error::UnknownDriver(url.to_owned()))?;
        let pool = options.apply(driver).connect_lazy(url)?;
        Ok(Self::with_pool(pool, driver, url))
    }

    fn with_pool(pool: AnyPool, driver: Driver, url: &str) -> Self {
        let changes = std::sync::Arc::new(live::ChangeHub::default());
        let capture = std::sync::Arc::new(capture::Capture::new(
            pool.clone(),
            driver,
            url,
            changes.clone(),
        ));
        Self {
            pool,
            driver,
            changes,
            capture,
            history_ready: Default::default(),
            comments_ready: Default::default(),
            reminders_ready: Default::default(),
        }
    }

    /// Every write seen (RFC 0043): the database says which tables changed,
    /// however they were changed — raw SQL, a migration, a sidecar, another
    /// process — and the live queries that read them re-run.
    ///
    /// SQLite and MySQL get a trigger per table counting its writes in
    /// `_elyra_changes`, read every 250 ms
    /// ([`capture_changes_every`](Self::capture_changes_every)); Postgres a
    /// statement trigger saying the table with `NOTIFY elyra_changes`. They're
    /// installed for every table now, again after each migration this
    /// `Database` runs, and with [`watch_tables`](Self::watch_tables). Inside a
    /// tokio runtime the watcher starts at once; else at the first
    /// `watch_tables`.
    pub fn capture_changes(self) -> Self {
        self.capture.turn_on();
        self.capture.start();
        self
    }

    /// How often the counts are read (SQLite, MySQL): 250 ms by default,
    /// never more often than every 50 ms.
    pub fn capture_changes_every(self, every: Duration) -> Self {
        self.capture.every(every);
        self
    }

    /// Install the triggers for every table there is now, and watch: for a
    /// table made after [`capture_changes`](Self::capture_changes) (raw SQL,
    /// or a migration another process ran). Turns capture on. The tables
    /// watched.
    pub async fn watch_tables(&self) -> Result<Vec<String>> {
        self.capture.turn_on();
        let tables = self.capture.install().await?;
        self.capture.start();
        Ok(tables)
    }

    /// Take out what [`watch_tables`](Self::watch_tables) installed (the
    /// triggers, `_elyra_changes`, `_elyra_notify()`), and stop watching.
    pub async fn unwatch_tables(&self) -> Result<()> {
        self.capture.uninstall().await
    }

    /// What change capture is doing.
    pub fn capture_status(&self) -> CaptureStatus {
        self.capture.status()
    }

    /// Run `work` inside a transaction, committing on `Ok` and rolling back on
    /// `Err` — Laravel's `DB::transaction`.
    ///
    /// ```ignore
    /// db.transaction(|tx| Box::pin(async move {
    ///     sqlx::query("UPDATE accounts SET balance = balance - 100 WHERE id = 1")
    ///         .execute(&mut **tx).await?;
    ///     Ok(())
    /// })).await?;
    /// ```
    pub async fn transaction<F, T>(&self, work: F) -> Result<T>
    where
        F: for<'c> FnOnce(
            &'c mut sqlx::Transaction<'static, sqlx::Any>,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<T>> + Send + 'c>,
        >,
    {
        // Changes reported inside (`touch`, model writes) go out on commit.
        live::hold(&self.changes, async {
            let mut tx = self.pool.begin().await?;
            match work(&mut tx).await {
                Ok(value) => {
                    tx.commit().await?;
                    Ok(value)
                }
                Err(e) => {
                    // Best effort: the original error is what the caller cares about.
                    let _ = tx.rollback().await;
                    Err(e)
                }
            }
        })
        .await
    }

    /// Start a transaction manually (remember to `commit`).
    pub async fn begin(&self) -> Result<sqlx::Transaction<'static, sqlx::Any>> {
        Ok(self.pool.begin().await?)
    }

    /// What changed in this database — the source live queries re-run from.
    /// See [`live`].
    pub fn changes(&self) -> &live::ChangeHub {
        &self.changes
    }

    /// Report that `key` changed: a table written with raw SQL (`"orders"`), or
    /// any other key (`"settings:theme"`). Inside [`transaction`](Self::transaction)
    /// it's sent on commit.
    pub fn touch(&self, key: &str) {
        self.changes.report(key);
    }

    /// Before a model-layer write to `table`: refused inside a live command.
    #[doc(hidden)]
    pub fn before_write(&self, table: &str) -> Result<()> {
        live::check_write(table)
    }

    /// After a model-layer write to `table` succeeded.
    #[doc(hidden)]
    pub fn wrote(&self, table: &str) {
        self.changes.report(table);
    }

    /// The underlying sqlx pool, for running queries.
    pub fn pool(&self) -> &AnyPool {
        &self.pool
    }

    /// The detected backend.
    pub fn driver(&self) -> Driver {
        self.driver
    }

    /// A [`Migrator`] for the given migrations directory, sharing this pool.
    pub fn migrator(&self, dir: impl Into<PathBuf>) -> Migrator {
        Migrator::new(dir.into(), self.pool.clone()).capturing(self.capture.clone())
    }
}
