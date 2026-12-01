//! A reminder on a record (RFC 0095): "remind me about this on Friday".
//!
//! A reminder is its user's own, by the command's user (as a history line
//! is, through [`crate::history::acting`]): a record, a time and a note.
//! When it's due the app tells them (`elyra::reminders`, the OS's
//! notification); it's then done, or snoozed to a later time. The reminders
//! live in `_elyra_reminders`, made the first time one is set; a write
//! re-runs the live queries that read them.

use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use sqlx::any::AnyArguments;

use crate::history::actor;
use crate::model::{bind_value, placeholder, Value};
use crate::schema::Schema;
use crate::{Database, Error, Result};

/// The table the reminders are kept in.
pub const TABLE: &str = "_elyra_reminders";

/// The longest note, in characters.
pub const MAX_NOTE: usize = 1_000;

/// One reminder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Reminder {
    pub id: i64,
    /// The model's table.
    pub model: String,
    /// The record's key.
    pub record: String,
    /// The record's title when it was set, as a history line keeps it.
    pub title: Option<String>,
    /// When it's due, unix seconds.
    pub at: i64,
    /// Plain text; may be empty.
    pub note: String,
    /// When it was marked done, unix seconds.
    pub done_at: Option<i64>,
    /// When the user was told it was due, unix seconds.
    pub told_at: Option<i64>,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

async fn ensure(db: &Database) -> Result<()> {
    if db.reminders_ready.load(Ordering::Acquire) {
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
            t.big_integer("at");
            t.text("note");
            t.big_integer("done_at").nullable();
            t.big_integer("told_at").nullable();
            t.index_on(&["model", "record"]);
            t.index_on(&["at"]);
        });
        for sql in schema.to_sql(db.driver()) {
            // Another window made it meanwhile: fine.
            let _ = sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(db.pool())
                .await;
        }
    }
    db.reminders_ready.store(true, Ordering::Release);
    Ok(())
}

/// The command's user's id, or none: the app's own (no one signed in).
fn me() -> Option<String> {
    actor().and_then(|a| a.id)
}

/// `user_id = ?`, or `user_id IS NULL` for the app's own.
fn mine_sql(driver: crate::Driver, values: &mut Vec<Value>) -> String {
    match me() {
        Some(id) => {
            values.push(Value::Text(id));
            format!("user_id = {}", placeholder(driver, values.len()))
        }
        None => "user_id IS NULL".into(),
    }
}

fn checked(at: i64, note: &str) -> Result<String> {
    if at <= 0 {
        return Err(Error::Query("a reminder needs a time".into()));
    }
    let note = note.trim();
    if note.chars().count() > MAX_NOTE {
        return Err(Error::Query(format!(
            "a reminder's note is at most {MAX_NOTE} characters"
        )));
    }
    Ok(note.to_owned())
}

async fn run(db: &Database, sql: String, values: &[Value]) -> Result<sqlx::any::AnyQueryResult> {
    let mut args = AnyArguments::default();
    for v in values {
        bind_value(&mut args, v)?;
    }
    Ok(sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
        .execute(db.pool())
        .await?)
}

const COLUMNS: &str = "id, model, record, title, at, note, done_at, told_at";

async fn fetch(db: &Database, sql: String, values: &[Value]) -> Result<Vec<Reminder>> {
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
        .map(|r| Reminder {
            id: r.try_get("id").unwrap_or(0),
            model: r.try_get("model").unwrap_or_default(),
            record: r.try_get("record").unwrap_or_default(),
            title: r.try_get("title").ok().flatten(),
            at: r.try_get("at").unwrap_or(0),
            note: r.try_get("note").unwrap_or_default(),
            done_at: r.try_get("done_at").ok().flatten(),
            told_at: r.try_get("told_at").ok().flatten(),
        })
        .collect())
}

/// The command's user's reminder `id`, or an error.
async fn own(db: &Database, id: i64) -> Result<Reminder> {
    ensure(db).await?;
    let mut values = vec![Value::Int(id)];
    let sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE id = {} AND {}",
        placeholder(db.driver(), 1),
        mine_sql(db.driver(), &mut values)
    );
    fetch(db, sql, &values)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| Error::Query(format!("no reminder {id}")))
}

/// A record's title as its reminders keep it: its model's `title = "…"`
/// field, or a `name`, `title` or `number` field's value.
pub fn title_of<M: crate::Model + Serialize>(record: &M) -> Option<String> {
    let row = serde_json::to_value(record).ok()?;
    crate::history::title_of(Some(&row), M::HISTORY_TITLE)
}

/// Remind the command's user of `model`'s record `record` (whose title is
/// `title`) at `at` (unix seconds), with `note`.
pub async fn set(
    db: &Database,
    model: &str,
    record: &str,
    title: Option<&str>,
    at: i64,
    note: &str,
) -> Result<Reminder> {
    ensure(db).await?;
    let note = checked(at, note)?;
    let driver = db.driver();
    let values = [
        Value::Text(model.into()),
        Value::Text(record.into()),
        title.map(|t| Value::Text(t.into())).unwrap_or(Value::Null),
        me().map(Value::Text).unwrap_or(Value::Null),
        Value::Int(at),
        Value::Text(note),
    ];
    let marks: Vec<String> = (1..=values.len()).map(|i| placeholder(driver, i)).collect();
    let insert = format!(
        "INSERT INTO {TABLE} (model, record, title, user_id, at, note) VALUES ({})",
        marks.join(", ")
    );
    let id = if driver == crate::Driver::MySql {
        run(db, insert, &values)
            .await?
            .last_insert_id()
            .ok_or_else(|| Error::Query("the reminder wasn't saved".into()))?
    } else {
        let mut args = AnyArguments::default();
        for v in &values {
            bind_value(&mut args, v)?;
        }
        let row = sqlx::query_with(sqlx::AssertSqlSafe(format!("{insert} RETURNING id")), args)
            .fetch_one(db.pool())
            .await?;
        sqlx::Row::try_get::<i64, _>(&row, "id")?
    };
    db.wrote(TABLE);
    own(db, id).await
}

/// The command's user's open reminders on `model`'s record, soonest first.
pub async fn of_record(db: &Database, model: &str, record: &str) -> Result<Vec<Reminder>> {
    ensure(db).await?;
    let driver = db.driver();
    let mut values = vec![Value::Text(model.into()), Value::Text(record.into())];
    let sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE model = {} AND record = {} AND done_at IS NULL AND {} ORDER BY at, id",
        placeholder(driver, 1),
        placeholder(driver, 2),
        mine_sql(driver, &mut values)
    );
    fetch(db, sql, &values).await
}

/// The command's user's reminders: the open ones soonest first, then (with
/// `done`) the done ones, the latest first; `limit` of them.
pub async fn mine(db: &Database, done: bool, limit: i64) -> Result<Vec<Reminder>> {
    ensure(db).await?;
    let mut values = Vec::new();
    let who = mine_sql(db.driver(), &mut values);
    let which = if done { "" } else { " AND done_at IS NULL" };
    let sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE {who}{which} \
         ORDER BY CASE WHEN done_at IS NULL THEN 0 ELSE 1 END, \
         CASE WHEN done_at IS NULL THEN at ELSE -done_at END, id LIMIT {}",
        limit.clamp(1, 1000)
    );
    fetch(db, sql, &values).await
}

/// Mark the command's user's reminder `id` done.
pub async fn done(db: &Database, id: i64) -> Result<Reminder> {
    own(db, id).await?;
    let driver = db.driver();
    run(
        db,
        format!(
            "UPDATE {TABLE} SET done_at = {} WHERE id = {}",
            placeholder(driver, 1),
            placeholder(driver, 2)
        ),
        &[Value::Int(now()), Value::Int(id)],
    )
    .await?;
    db.wrote(TABLE);
    own(db, id).await
}

/// Move the command's user's reminder `id` to `at`: open again, to be told
/// again then.
pub async fn snooze(db: &Database, id: i64, at: i64) -> Result<Reminder> {
    let was = own(db, id).await?;
    checked(at, &was.note)?;
    let driver = db.driver();
    run(
        db,
        format!(
            "UPDATE {TABLE} SET at = {}, done_at = NULL, told_at = NULL WHERE id = {}",
            placeholder(driver, 1),
            placeholder(driver, 2)
        ),
        &[Value::Int(at), Value::Int(id)],
    )
    .await?;
    db.wrote(TABLE);
    own(db, id).await
}

/// Delete the command's user's reminder `id`.
pub async fn delete(db: &Database, id: i64) -> Result<()> {
    own(db, id).await?;
    run(
        db,
        format!(
            "DELETE FROM {TABLE} WHERE id = {}",
            placeholder(db.driver(), 1)
        ),
        &[Value::Int(id)],
    )
    .await?;
    db.wrote(TABLE);
    Ok(())
}

/// Every reminder due by `now` (unix seconds) and not told yet, whoever's,
/// the oldest first: what the app tells on this machine.
pub async fn due(db: &Database, now: i64) -> Result<Vec<Reminder>> {
    ensure(db).await?;
    let sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE at <= {} AND done_at IS NULL AND told_at IS NULL ORDER BY at, id LIMIT 100",
        placeholder(db.driver(), 1)
    );
    fetch(db, sql, &[Value::Int(now)]).await
}

/// The reminder `id` has been told.
pub async fn told(db: &Database, id: i64) -> Result<()> {
    ensure(db).await?;
    let driver = db.driver();
    run(
        db,
        format!(
            "UPDATE {TABLE} SET told_at = {} WHERE id = {}",
            placeholder(driver, 1),
            placeholder(driver, 2)
        ),
        &[Value::Int(now()), Value::Int(id)],
    )
    .await?;
    db.wrote(TABLE);
    Ok(())
}
