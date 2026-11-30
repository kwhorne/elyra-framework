//! A record's history (RFC 0089): who changed what, and when.
//!
//! A model with `#[model(history)]` writes a line here for each create,
//! update, delete and restore through the model layer: the record, the user
//! (the command's, through [`acting`]), when, and each changed field's value
//! before and after. A query's many-row write (`update`, `delete`,
//! `soft_delete`, `restore`) writes a line per row, all with one `batch`.
//! The lines live in `_elyra_history`, made the first time a line is written.

use std::future::Future;
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};

use sqlx::any::AnyArguments;

use crate::model::{bind_value, placeholder, Value};
use crate::schema::Schema;
use crate::{Database, Result};

/// The table the lines are kept in.
pub const TABLE: &str = "_elyra_history";

/// Columns a line never has: the row's own bookkeeping.
const BOOKKEEPING: &[&str] = &["created_at", "updated_at", "deleted_at"];

/// Who a write is by: the signed-in user, set around a command's run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Actor {
    pub id: Option<String>,
    pub name: String,
}

/// One change to a record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Line {
    pub id: i64,
    /// Unix seconds.
    pub at: i64,
    /// `null`: the app itself (a job, a seeder, a write outside a command).
    pub user: Option<Actor>,
    /// `created`, `updated`, `deleted` or `restored`.
    pub action: String,
    /// Each changed field: `[before, after]`.
    #[cfg_attr(feature = "specta", specta(type = std::collections::BTreeMap<String, (serde_json::Value, serde_json::Value)>))]
    pub changes: Map<String, Json>,
    /// One id for every row a single many-row write changed.
    pub batch: Option<String>,
    /// How many rows that write changed.
    pub batch_size: Option<i64>,
}

tokio::task_local! {
    static ACTOR: Option<Actor>;
}

/// Run `fut` with `actor` as who its writes are by. The framework wraps each
/// command's run in it, from the signed-in user.
pub async fn acting<F: Future>(actor: Option<Actor>, fut: F) -> F::Output {
    ACTOR.scope(actor, fut).await
}

/// Who the current write is by, if anyone said.
pub fn actor() -> Option<Actor> {
    ACTOR.try_with(Clone::clone).ok().flatten()
}

/// The fields that differ between two rows as JSON objects: `{ field:
/// [before, after] }`, without the row's bookkeeping or `skip`'s fields. A
/// missing side is `null`.
pub fn changes(before: Option<&Json>, after: Option<&Json>, skip: &[&str]) -> Map<String, Json> {
    let empty = Map::new();
    let b = before.and_then(Json::as_object).unwrap_or(&empty);
    let a = after.and_then(Json::as_object).unwrap_or(&empty);
    let mut out = Map::new();
    for key in b.keys().chain(a.keys()) {
        if out.contains_key(key)
            || BOOKKEEPING.contains(&key.as_str())
            || skip.contains(&key.as_str())
        {
            continue;
        }
        let was = b.get(key).cloned().unwrap_or(Json::Null);
        let now = a.get(key).cloned().unwrap_or(Json::Null);
        if was != now {
            out.insert(key.clone(), Json::Array(vec![was, now]));
        }
    }
    out
}

/// A row's key as the lines keep it: its key fields' values, `:`-joined.
pub fn key_of(row: &Json, key: &[&str]) -> String {
    key.iter()
        .map(|k| match row.get(*k) {
            Some(Json::String(s)) => s.clone(),
            Some(Json::Null) | None => String::new(),
            Some(other) => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(":")
}

/// A new batch's id, for a many-row write's lines.
pub fn new_batch() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:x}-{:x}", now.as_secs(), now.subsec_nanos())
}

async fn ensure(db: &Database) -> Result<()> {
    if db.history_ready.load(Ordering::Acquire) {
        return Ok(());
    }
    let exists = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT 1 FROM {TABLE} WHERE 1 = 0"
    )))
    .fetch_optional(db.pool())
    .await
    .is_ok();
    if !exists {
        let schema = Schema::create(TABLE, |t| {
            t.id();
            t.string("model");
            t.string("record");
            t.string("user_id").nullable();
            t.string("user_name").nullable();
            t.big_integer("at");
            t.string("action");
            t.text("changes");
            t.string("batch").nullable();
            t.big_integer("batch_size").nullable();
            t.index_on(&["model", "record"]);
        });
        for sql in schema.to_sql(db.driver()) {
            // Another window made it meanwhile: fine.
            let _ = sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(db.pool())
                .await;
        }
    }
    db.history_ready.store(true, Ordering::Release);
    Ok(())
}

/// Write a line for `model`'s record `record`.
pub async fn record(
    db: &Database,
    model: &str,
    record: &str,
    action: &str,
    changes: Map<String, Json>,
    batch: Option<(&str, usize)>,
) -> Result<()> {
    ensure(db).await?;
    let who = actor();
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let driver = db.driver();
    let values: Vec<Value> = vec![
        Value::Text(model.into()),
        Value::Text(record.into()),
        who.as_ref()
            .and_then(|w| w.id.clone())
            .map(Value::Text)
            .unwrap_or(Value::Null),
        who.as_ref()
            .map(|w| Value::Text(w.name.clone()))
            .unwrap_or(Value::Null),
        Value::Int(at),
        Value::Text(action.into()),
        Value::Text(Json::Object(changes).to_string()),
        batch
            .map(|(id, _)| Value::Text(id.into()))
            .unwrap_or(Value::Null),
        batch
            .map(|(_, n)| Value::Int(n as i64))
            .unwrap_or(Value::Null),
    ];
    let marks: Vec<String> = (1..=values.len()).map(|i| placeholder(driver, i)).collect();
    let sql = format!(
        "INSERT INTO {TABLE} (model, record, user_id, user_name, at, action, changes, batch, batch_size) VALUES ({})",
        marks.join(", ")
    );
    let mut args = AnyArguments::default();
    for v in &values {
        bind_value(&mut args, v)?;
    }
    sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
        .execute(db.pool())
        .await?;
    db.wrote(TABLE);
    Ok(())
}

/// `model`'s record's lines, newest first: `limit` of them, before the line
/// `before` (a page's cursor) when given.
pub async fn lines(
    db: &Database,
    model: &str,
    record: &str,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Line>> {
    ensure(db).await?;
    crate::live::depends_on(TABLE);
    let driver = db.driver();
    let mut sql = format!(
        "SELECT id, at, user_id, user_name, action, changes, batch, batch_size FROM {TABLE} WHERE model = {} AND record = {}",
        placeholder(driver, 1),
        placeholder(driver, 2)
    );
    let mut values = vec![Value::Text(model.into()), Value::Text(record.into())];
    if let Some(id) = before {
        sql.push_str(&format!(" AND id < {}", placeholder(driver, 3)));
        values.push(Value::Int(id));
    }
    sql.push_str(&format!(" ORDER BY id DESC LIMIT {}", limit.clamp(1, 200)));
    let mut args = AnyArguments::default();
    for v in &values {
        bind_value(&mut args, v)?;
    }
    use sqlx::Row;
    let rows = sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
        .fetch_all(db.pool())
        .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let user_name: Option<String> = r.try_get("user_name").ok().flatten();
            Line {
                id: r.try_get("id").unwrap_or(0),
                at: r.try_get("at").unwrap_or(0),
                user: user_name.map(|name| Actor {
                    id: r.try_get("user_id").ok().flatten(),
                    name,
                }),
                action: r.try_get("action").unwrap_or_default(),
                changes: r
                    .try_get::<String, _>("changes")
                    .ok()
                    .and_then(|s| serde_json::from_str::<Map<String, Json>>(&s).ok())
                    .unwrap_or_default(),
                batch: r.try_get("batch").ok().flatten(),
                batch_size: r.try_get("batch_size").ok().flatten(),
            }
        })
        .collect())
}

/// Delete the lines older than `seconds` ago, all models'. The number deleted.
pub async fn prune(db: &Database, seconds: i64) -> Result<u64> {
    ensure(db).await?;
    let cutoff = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        - seconds;
    let sql = format!(
        "DELETE FROM {TABLE} WHERE at < {}",
        placeholder(db.driver(), 1)
    );
    let mut args = AnyArguments::default();
    bind_value(&mut args, &Value::Int(cutoff))?;
    let done = sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
        .execute(db.pool())
        .await?;
    db.wrote(TABLE);
    Ok(done.rows_affected())
}
