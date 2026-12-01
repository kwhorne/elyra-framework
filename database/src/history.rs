//! A record's history (RFC 0089): who changed what, and when.
//!
//! A model with `#[model(history)]` writes a line here for each create,
//! update, delete and restore through the model layer: the record, the user
//! (the command's, through [`acting`]), when, and each changed field's value
//! before and after. A query's many-row write (`update`, `delete`,
//! `soft_delete`, `restore`) writes a line per row, all with one `batch`.
//! The lines live in `_elyra_history`, made the first time a line is written.
//!
//! [`activity`] reads them across records (RFC 0090): every model's, by
//! who, what and when, a batch as one line.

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
    /// The model's table.
    pub model: String,
    /// The record's key.
    pub record: String,
    /// The record's title when the line was written (RFC 0090): its
    /// `title` field's, or a `name`, `title` or `number` field's.
    pub title: Option<String>,
    /// Unix seconds.
    pub at: i64,
    /// `null`: the app itself (a job, a seeder, a write outside a command).
    pub user: Option<Actor>,
    /// `created`, `updated`, `deleted` or `restored`.
    pub action: String,
    /// Each changed field: `[before, after]`.
    #[cfg_attr(feature = "specta", specta(type = std::collections::BTreeMap<String, (serde_json::Value, serde_json::Value)>))]
    pub changes: Map<String, Json>,
    /// A person field's ids, named (RFC 0096): `{ id: name }`, kept with
    /// the line over Laravel, so it reads after they leave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    pub names: Option<std::collections::BTreeMap<String, String>>,
    /// One id for every row a single many-row write changed.
    pub batch: Option<String>,
    /// How many rows that write changed.
    pub batch_size: Option<i64>,
    /// The line this one put back (RFC 0091): its fields' values from before.
    pub put_back: Option<i64>,
}

/// Who changed a field after a line, and when (RFC 0091).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Since {
    pub by: Option<Actor>,
    /// Unix seconds.
    pub at: i64,
}

/// What putting a line back did (RFC 0091): the fields put back, and the
/// ones left as they are, changed by someone since.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PutBack {
    pub put_back: Vec<String>,
    pub skipped: std::collections::BTreeMap<String, Since>,
}

/// What putting a batch back did (RFC 0091): how many rows, and why each
/// other one wasn't, by its key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PutBackMany {
    pub put_back: i64,
    pub failed: std::collections::BTreeMap<String, String>,
}

tokio::task_local! {
    static ACTOR: Option<Actor>;
    /// The line the writes put back (RFC 0091).
    static PUTTING_BACK: i64;
    /// The batch writes one at a time share (RFC 0091), and its size.
    static BATCH: (String, usize);
}

/// Run `fut` with its writes' lines saying they put back the line `line`.
pub async fn putting_back<F: Future>(line: i64, fut: F) -> F::Output {
    PUTTING_BACK.scope(line, fut).await
}

/// Run `fut` with its writes' lines under one new batch of `size` rows, for
/// a many-row write made one row at a time.
pub async fn batched<F: Future>(size: usize, fut: F) -> F::Output {
    BATCH.scope((new_batch(), size), fut).await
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

/// A row's title, its `field`'s value as text, when it has one.
pub fn title_of(row: Option<&Json>, field: Option<&str>) -> Option<String> {
    match row?.get(field?)? {
        Json::Null => None,
        Json::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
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
            t.string("title").nullable();
            t.string("user_id").nullable();
            t.string("user_name").nullable();
            t.big_integer("at");
            t.string("action");
            t.text("changes");
            t.string("batch").nullable();
            t.big_integer("batch_size").nullable();
            t.big_integer("put_back").nullable();
            t.index_on(&["model", "record"]);
            t.index_on(&["at"]);
            t.index_on(&["batch"]);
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
    title: Option<String>,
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
        title.map(Value::Text).unwrap_or(Value::Null),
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
            .or_else(|| BATCH.try_with(|(id, _)| Value::Text(id.clone())).ok())
            .unwrap_or(Value::Null),
        batch
            .map(|(_, n)| Value::Int(n as i64))
            .or_else(|| BATCH.try_with(|(_, n)| Value::Int(*n as i64)).ok())
            .unwrap_or(Value::Null),
        PUTTING_BACK
            .try_with(|line| Value::Int(*line))
            .unwrap_or(Value::Null),
    ];
    let marks: Vec<String> = (1..=values.len()).map(|i| placeholder(driver, i)).collect();
    let sql = format!(
        "INSERT INTO {TABLE} (model, record, title, user_id, user_name, at, action, changes, batch, batch_size, put_back) VALUES ({})",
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

/// The columns a line is read from.
const COLUMNS: &str =
    "id, model, record, title, at, user_id, user_name, action, changes, batch, batch_size, put_back";

/// The lines `sql` selects with `values` bound.
async fn fetch(db: &Database, sql: String, values: &[Value]) -> Result<Vec<Line>> {
    crate::live::depends_on(TABLE);
    let mut args = AnyArguments::default();
    for v in values {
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
                model: r.try_get("model").unwrap_or_default(),
                record: r.try_get("record").unwrap_or_default(),
                title: r.try_get("title").ok().flatten(),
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
                // Locally there are no person fields (RFC 0096).
                names: None,
                batch: r.try_get("batch").ok().flatten(),
                batch_size: r.try_get("batch_size").ok().flatten(),
                put_back: r.try_get("put_back").ok().flatten(),
            }
        })
        .collect())
}

/// The line `id`.
pub async fn line(db: &Database, id: i64) -> Result<Option<Line>> {
    ensure(db).await?;
    let sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE id = {}",
        placeholder(db.driver(), 1)
    );
    Ok(fetch(db, sql, &[Value::Int(id)]).await?.into_iter().next())
}

/// Who changed `field` of `model`'s record after the line `after`, the
/// newest such line: why a field isn't put back (RFC 0091).
pub async fn since(
    db: &Database,
    model: &str,
    record: &str,
    after: i64,
    field: &str,
) -> Result<Option<Since>> {
    ensure(db).await?;
    let driver = db.driver();
    let sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE model = {} AND record = {} AND id > {} ORDER BY id DESC",
        placeholder(driver, 1),
        placeholder(driver, 2),
        placeholder(driver, 3)
    );
    let values = [
        Value::Text(model.into()),
        Value::Text(record.into()),
        Value::Int(after),
    ];
    Ok(fetch(db, sql, &values)
        .await?
        .into_iter()
        .find(|l| l.changes.contains_key(field))
        .map(|l| Since {
            by: l.user,
            at: l.at,
        }))
}

/// A JSON value as the model layer writes it.
pub fn json_value(value: &Json) -> Value {
    match value {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map(Value::Int)
            .or_else(|| n.as_f64().map(Value::Real))
            .unwrap_or(Value::Null),
        Json::String(s) => Value::Text(s.clone()),
        other => Value::Text(other.to_string()),
    }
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
    let driver = db.driver();
    let mut sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE model = {} AND record = {}",
        placeholder(driver, 1),
        placeholder(driver, 2)
    );
    let mut values = vec![Value::Text(model.into()), Value::Text(record.into())];
    if let Some(id) = before {
        sql.push_str(&format!(" AND id < {}", placeholder(driver, 3)));
        values.push(Value::Int(id));
    }
    sql.push_str(&format!(" ORDER BY id DESC LIMIT {}", limit.clamp(1, 200)));
    fetch(db, sql, &values).await
}

/// Which lines [`activity`] reads (RFC 0090).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ActivityFilter {
    /// The models' tables to read: the ones the user may view. None is
    /// no lines, not every model's.
    #[serde(default)]
    pub models: Vec<String>,
    /// Only a user's lines, by their id.
    #[serde(default)]
    pub user: Option<String>,
    /// Only these actions (`created`, `updated`, `deleted`, `restored`).
    #[serde(default)]
    pub actions: Vec<String>,
    /// From this time on, unix seconds.
    #[serde(default)]
    pub since: Option<i64>,
    /// Before this time, unix seconds.
    #[serde(default)]
    pub until: Option<i64>,
}

/// `IN (..)` over `items`, its placeholders numbered from `values`' length.
pub(crate) fn any_of(driver: crate::Driver, items: &[String], values: &mut Vec<Value>) -> String {
    let marks: Vec<String> = items
        .iter()
        .map(|item| {
            values.push(Value::Text(item.clone()));
            placeholder(driver, values.len())
        })
        .collect();
    format!("IN ({})", marks.join(", "))
}

/// The lines across records (RFC 0090), newest first: `limit` of them,
/// before the line `before` when given. A batch is one line, its newest,
/// with `batch_size`; [`batch`] has its rows.
pub async fn activity(
    db: &Database,
    filter: &ActivityFilter,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Line>> {
    if filter.models.is_empty() {
        return Ok(Vec::new());
    }
    ensure(db).await?;
    let driver = db.driver();
    let mut values = Vec::new();
    let mut sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE model {}",
        any_of(driver, &filter.models, &mut values)
    );
    if let Some(user) = &filter.user {
        values.push(Value::Text(user.clone()));
        sql.push_str(&format!(
            " AND user_id = {}",
            placeholder(driver, values.len())
        ));
    }
    if !filter.actions.is_empty() {
        sql.push_str(&format!(
            " AND action {}",
            any_of(driver, &filter.actions, &mut values)
        ));
    }
    if let Some(since) = filter.since {
        values.push(Value::Int(since));
        sql.push_str(&format!(" AND at >= {}", placeholder(driver, values.len())));
    }
    if let Some(until) = filter.until {
        values.push(Value::Int(until));
        sql.push_str(&format!(" AND at < {}", placeholder(driver, values.len())));
    }
    if let Some(id) = before {
        values.push(Value::Int(id));
        sql.push_str(&format!(" AND id < {}", placeholder(driver, values.len())));
    }
    // A batch is its newest line.
    sql.push_str(&format!(
        " AND (batch IS NULL OR id IN (SELECT MAX(id) FROM {TABLE} WHERE batch IS NOT NULL GROUP BY batch))"
    ));
    sql.push_str(&format!(" ORDER BY id DESC LIMIT {}", limit.clamp(1, 200)));
    fetch(db, sql, &values).await
}

/// A batch's lines, in the order they were written: `limit` of them, after
/// the line `after` when given.
pub async fn batch(
    db: &Database,
    batch: &str,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Line>> {
    ensure(db).await?;
    let driver = db.driver();
    let mut values = vec![Value::Text(batch.into())];
    let mut sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE batch = {}",
        placeholder(driver, 1)
    );
    if let Some(id) = after {
        values.push(Value::Int(id));
        sql.push_str(&format!(" AND id > {}", placeholder(driver, 2)));
    }
    sql.push_str(&format!(" ORDER BY id LIMIT {}", limit.clamp(1, 1000)));
    fetch(db, sql, &values).await
}

/// The users who wrote lines of these models: each once, by their id, with
/// the name of their newest line.
pub async fn users(db: &Database, models: &[String]) -> Result<Vec<Actor>> {
    if models.is_empty() {
        return Ok(Vec::new());
    }
    ensure(db).await?;
    crate::live::depends_on(TABLE);
    let mut values = Vec::new();
    let sql = format!(
        "SELECT user_id, user_name FROM {TABLE} WHERE id IN \
         (SELECT MAX(id) FROM {TABLE} WHERE user_name IS NOT NULL AND model {} GROUP BY user_id) \
         ORDER BY user_name",
        any_of(db.driver(), models, &mut values)
    );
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
        .filter_map(|r| {
            Some(Actor {
                id: r.try_get("user_id").ok().flatten(),
                name: r.try_get::<Option<String>, _>("user_name").ok().flatten()?,
            })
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
