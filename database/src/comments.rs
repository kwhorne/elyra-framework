//! Comments on a record (RFC 0092): the conversation beside its history.
//!
//! A comment is a record's, by the command's user (as a history line is,
//! through [`crate::history::acting`]): plain text, with `@[name](id)` for
//! a mention. Its author edits or deletes it, or a moderator. The comments
//! live in `_elyra_comments`, made the first time one is posted; a write
//! re-runs the live queries that read them.

use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sqlx::any::AnyArguments;

use crate::history::{actor, Actor};
use crate::model::{bind_value, placeholder, Value};
use crate::schema::Schema;
use crate::{Database, Error, Result};

/// The table the comments are kept in.
pub const TABLE: &str = "_elyra_comments";

/// The longest comment, in characters.
pub const MAX_LENGTH: usize = 10_000;

/// One comment on a record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Comment {
    pub id: i64,
    /// The model's table.
    pub model: String,
    /// The record's key.
    pub record: String,
    /// The record's title when the comment was posted (RFC 0093), as a
    /// history line keeps it.
    pub title: Option<String>,
    /// Unix seconds.
    pub at: i64,
    /// `null`: the app itself, a write outside a signed-in user's command.
    pub author: Option<Actor>,
    /// Plain text; `@[Grace](9)` for a mention.
    pub body: String,
    /// The people it mentions, in order, each once.
    pub mentions: Vec<Actor>,
    /// When its author last changed it, unix seconds.
    pub edited_at: Option<i64>,
}

/// The people `body` mentions: each `@[name](id)`, in order, each once.
pub fn mentions(body: &str) -> Vec<Actor> {
    let mut out: Vec<Actor> = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("@[") {
        rest = &rest[start + 2..];
        let Some(close) = rest.find("](") else { break };
        let name = &rest[..close];
        let after = &rest[close + 2..];
        let Some(end) = after.find(')') else { break };
        let id = &after[..end];
        if !name.is_empty()
            && !name.contains(['[', ']', '\n'])
            && !id.is_empty()
            && !id.contains(['(', ' ', '\n'])
        {
            if !out.iter().any(|a| a.id.as_deref() == Some(id)) {
                out.push(Actor {
                    id: Some(id.to_owned()),
                    name: name.to_owned(),
                });
            }
            rest = &after[end + 1..];
        }
    }
    out
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

async fn ensure(db: &Database) -> Result<()> {
    if db.comments_ready.load(Ordering::Acquire) {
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
            t.string("author_id").nullable();
            t.string("author_name").nullable();
            t.text("body");
            t.text("mentions");
            t.big_integer("at");
            t.big_integer("edited_at").nullable();
            t.index_on(&["model", "record"]);
        });
        for sql in schema.to_sql(db.driver()) {
            // Another window made it meanwhile: fine.
            let _ = sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(db.pool())
                .await;
        }
    }
    db.comments_ready.store(true, Ordering::Release);
    Ok(())
}

/// What a comment may say: not empty, not too long.
fn checked(body: &str) -> Result<String> {
    let body = body.trim();
    if body.is_empty() {
        return Err(Error::Query("a comment can't be empty".into()));
    }
    if body.chars().count() > MAX_LENGTH {
        return Err(Error::Query(format!(
            "a comment is at most {MAX_LENGTH} characters"
        )));
    }
    Ok(body.to_owned())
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

const COLUMNS: &str =
    "id, model, record, title, at, author_id, author_name, body, mentions, edited_at";

async fn fetch(db: &Database, sql: String, values: &[Value]) -> Result<Vec<Comment>> {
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
            let author_name: Option<String> = r.try_get("author_name").ok().flatten();
            Comment {
                id: r.try_get("id").unwrap_or(0),
                model: r.try_get("model").unwrap_or_default(),
                record: r.try_get("record").unwrap_or_default(),
                title: r.try_get("title").ok().flatten(),
                at: r.try_get("at").unwrap_or(0),
                author: author_name.map(|name| Actor {
                    id: r.try_get("author_id").ok().flatten(),
                    name,
                }),
                body: r.try_get("body").unwrap_or_default(),
                mentions: r
                    .try_get::<String, _>("mentions")
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default(),
                edited_at: r.try_get("edited_at").ok().flatten(),
            }
        })
        .collect())
}

/// The comment `id`.
pub async fn find(db: &Database, id: i64) -> Result<Option<Comment>> {
    ensure(db).await?;
    let sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE id = {}",
        placeholder(db.driver(), 1)
    );
    Ok(fetch(db, sql, &[Value::Int(id)]).await?.into_iter().next())
}

/// A record's title as its comments keep it (RFC 0093): its model's
/// `title = "…"` field, or a `name`, `title` or `number` field's value.
pub fn title_of<M: crate::Model + Serialize>(record: &M) -> Option<String> {
    let row = serde_json::to_value(record).ok()?;
    crate::history::title_of(Some(&row), M::HISTORY_TITLE)
}

/// Post a comment on `model`'s record `record` (whose title is `title`),
/// by the command's user.
pub async fn post(
    db: &Database,
    model: &str,
    record: &str,
    title: Option<&str>,
    body: &str,
) -> Result<Comment> {
    ensure(db).await?;
    let body = checked(body)?;
    let who = actor();
    let mentioned = mentions(&body);
    let at = now();
    let driver = db.driver();
    let values = [
        Value::Text(model.into()),
        Value::Text(record.into()),
        title.map(|t| Value::Text(t.into())).unwrap_or(Value::Null),
        who.as_ref()
            .and_then(|w| w.id.clone())
            .map(Value::Text)
            .unwrap_or(Value::Null),
        who.as_ref()
            .map(|w| Value::Text(w.name.clone()))
            .unwrap_or(Value::Null),
        Value::Text(body.clone()),
        Value::Text(serde_json::to_string(&mentioned).unwrap_or_else(|_| "[]".into())),
        Value::Int(at),
    ];
    let marks: Vec<String> = (1..=values.len()).map(|i| placeholder(driver, i)).collect();
    let insert = format!(
        "INSERT INTO {TABLE} (model, record, title, author_id, author_name, body, mentions, at) VALUES ({})",
        marks.join(", ")
    );
    // Its id, as the model layer's insert reads it back.
    let id = if driver == crate::Driver::MySql {
        run(db, insert, &values)
            .await?
            .last_insert_id()
            .ok_or_else(|| Error::Query("the comment wasn't saved".into()))?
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
    find(db, id)
        .await?
        .ok_or_else(|| Error::Query("the comment wasn't saved".into()))
}

/// Whether the command's user may change `comment`: its author, or anyone
/// when `moderate`.
fn may_change(comment: &Comment, moderate: bool) -> bool {
    if moderate {
        return true;
    }
    let me = actor();
    match (&comment.author, &me) {
        (Some(author), Some(me)) => author.id.is_some() && author.id == me.id,
        // The app's own, changed by the app.
        (None, None) => true,
        _ => false,
    }
}

/// Change the comment `id`'s body: its author, or a moderator (`moderate`).
pub async fn edit(db: &Database, id: i64, body: &str, moderate: bool) -> Result<Comment> {
    let Some(comment) = find(db, id).await? else {
        return Err(Error::Query(format!("no comment {id}")));
    };
    if !may_change(&comment, moderate) {
        return Err(Error::Query("only its author may change a comment".into()));
    }
    let body = checked(body)?;
    let driver = db.driver();
    run(
        db,
        format!(
            "UPDATE {TABLE} SET body = {}, mentions = {}, edited_at = {} WHERE id = {}",
            placeholder(driver, 1),
            placeholder(driver, 2),
            placeholder(driver, 3),
            placeholder(driver, 4)
        ),
        &[
            Value::Text(body.clone()),
            Value::Text(serde_json::to_string(&mentions(&body)).unwrap_or_else(|_| "[]".into())),
            Value::Int(now()),
            Value::Int(id),
        ],
    )
    .await?;
    db.wrote(TABLE);
    find(db, id)
        .await?
        .ok_or_else(|| Error::Query(format!("no comment {id}")))
}

/// Delete the comment `id`: its author, or a moderator (`moderate`).
pub async fn delete(db: &Database, id: i64, moderate: bool) -> Result<()> {
    let Some(comment) = find(db, id).await? else {
        return Err(Error::Query(format!("no comment {id}")));
    };
    if !may_change(&comment, moderate) {
        return Err(Error::Query("only its author may delete a comment".into()));
    }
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

/// `model`'s record's comments, newest first: `limit` of them, before the
/// comment `before` when given.
pub async fn list(
    db: &Database,
    model: &str,
    record: &str,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Comment>> {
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

/// The comments across records (RFC 0093), newest first: `limit` of them,
/// before the comment `before` when given. `filter`'s `user` is the
/// author; its `actions`, when given, must name `commented`.
pub async fn activity(
    db: &Database,
    filter: &crate::history::ActivityFilter,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Comment>> {
    if filter.models.is_empty()
        || (!filter.actions.is_empty() && !filter.actions.iter().any(|a| a == "commented"))
    {
        return Ok(Vec::new());
    }
    ensure(db).await?;
    let driver = db.driver();
    let mut values = Vec::new();
    let mut sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE model {}",
        crate::history::any_of(driver, &filter.models, &mut values)
    );
    if let Some(user) = &filter.user {
        values.push(Value::Text(user.clone()));
        sql.push_str(&format!(
            " AND author_id = {}",
            placeholder(driver, values.len())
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
    sql.push_str(&format!(" ORDER BY id DESC LIMIT {}", limit.clamp(1, 200)));
    fetch(db, sql, &values).await
}

/// The authors of these models' comments: each once, by their id, with the
/// name of their newest comment.
pub async fn authors(db: &Database, models: &[String]) -> Result<Vec<Actor>> {
    if models.is_empty() {
        return Ok(Vec::new());
    }
    ensure(db).await?;
    crate::live::depends_on(TABLE);
    let mut values = Vec::new();
    let sql = format!(
        "SELECT author_id, author_name FROM {TABLE} WHERE id IN \
         (SELECT MAX(id) FROM {TABLE} WHERE author_name IS NOT NULL AND model {} GROUP BY author_id) \
         ORDER BY author_name",
        crate::history::any_of(db.driver(), models, &mut values)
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
                id: r.try_get("author_id").ok().flatten(),
                name: r
                    .try_get::<Option<String>, _>("author_name")
                    .ok()
                    .flatten()?,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_s_mentions() {
        let found = mentions("@[Grace Hopper](9), see this. And @[Ada](7) and @[Grace Hopper](9) again; @[broken](x y) @not");
        let names: Vec<_> = found
            .iter()
            .map(|a| (a.name.as_str(), a.id.as_deref()))
            .collect();
        assert_eq!(names, [("Grace Hopper", Some("9")), ("Ada", Some("7"))]);
        assert!(mentions("no one here").is_empty());
        assert!(mentions("@[unclosed](9").is_empty());
    }
}
