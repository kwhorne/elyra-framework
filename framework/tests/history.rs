//! A record's history (RFC 0089) against real (temp-file) SQLite: each
//! write through the model layer a line in `_elyra_history`, a many-row
//! write's lines under one batch, the user from `history::acting`.
#![cfg(feature = "database")]

use elyra::db::history::{self, Actor};
use elyra::db::sqlx;
use elyra::{Database, Model};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Model, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[model(table = "invoices", timestamps, soft_deletes, history)]
struct Invoice {
    id: i64,
    number: String,
    status: String,
    amount: i64,
    #[model(no_history)]
    secret: String,
    created_at: i64,
    updated_at: i64,
    deleted_at: Option<i64>,
}

async fn db(tag: &str) -> Database {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("elyra-history-{tag}-{nanos}.db"));
    let db = Database::connect(&elyra::db::sqlite_url(&path))
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE invoices (\
            id INTEGER PRIMARY KEY AUTOINCREMENT, number TEXT NOT NULL, status TEXT NOT NULL, \
            amount INTEGER NOT NULL, secret TEXT NOT NULL, created_at INTEGER NOT NULL, \
            updated_at INTEGER NOT NULL, deleted_at INTEGER)",
    )
    .execute(db.pool())
    .await
    .unwrap();
    db
}

fn invoice(number: &str) -> Invoice {
    Invoice {
        id: 0,
        number: number.into(),
        status: "open".into(),
        amount: 100,
        secret: "s3cret".into(),
        created_at: 0,
        updated_at: 0,
        deleted_at: None,
    }
}

#[tokio::test]
async fn each_write_is_a_line_by_its_user() {
    let db = db("lines").await;
    let ada = Actor {
        id: Some("7".into()),
        name: "Ada".into(),
    };
    let mut a = invoice("A-1");
    history::acting(Some(ada.clone()), a.insert(&db))
        .await
        .unwrap();

    // Changed: only what changed, the secret and the timestamps left out.
    a.status = "paid".into();
    a.secret = "other".into();
    history::acting(Some(ada.clone()), a.update(&db))
        .await
        .unwrap();
    // Unchanged: no line.
    a.update(&db).await.unwrap();

    let lines = history::lines(&db, "invoices", &a.id.to_string(), None, 25)
        .await
        .unwrap();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0].action, "updated");
    assert_eq!(lines[0].user, Some(ada.clone()));
    assert_eq!(
        serde_json::Value::Object(lines[0].changes.clone()),
        json!({ "status": ["open", "paid"] })
    );
    assert_eq!(lines[1].action, "created");
    assert_eq!(lines[1].changes["number"], json!([null, "A-1"]));
    assert!(
        !lines[1].changes.contains_key("secret"),
        "{:?}",
        lines[1].changes
    );
    assert!(!lines[1].changes.contains_key("created_at"));

    // A page at a time: before the newest, the next.
    let older = history::lines(&db, "invoices", &a.id.to_string(), Some(lines[0].id), 25)
        .await
        .unwrap();
    assert_eq!(older.len(), 1);
    assert_eq!(older[0].action, "created");

    // A write outside a command is the app's.
    a.amount = 5;
    a.update(&db).await.unwrap();
    let lines = history::lines(&db, "invoices", &a.id.to_string(), None, 1)
        .await
        .unwrap();
    assert_eq!(lines[0].user, None);
    assert_eq!(
        serde_json::Value::Object(lines[0].changes.clone()),
        json!({ "amount": [100, 5] })
    );
}

#[tokio::test]
async fn a_many_row_write_is_a_line_a_row_under_one_batch() {
    let db = db("batch").await;
    let mut ids = Vec::new();
    for n in ["B-1", "B-2", "B-3"] {
        let mut i = invoice(n);
        i.insert(&db).await.unwrap();
        ids.push(i.id);
    }
    let updated = Invoice::query()
        .where_in("id", ids.clone())
        .update(&db, &[("status", "paid".into())])
        .await
        .unwrap();
    assert_eq!(updated, 3);
    let mut batches = Vec::new();
    for id in &ids {
        let line = &history::lines(&db, "invoices", &id.to_string(), None, 1)
            .await
            .unwrap()[0];
        assert_eq!(line.action, "updated");
        assert_eq!(
            serde_json::Value::Object(line.changes.clone()),
            json!({ "status": ["open", "paid"] })
        );
        assert_eq!(line.batch_size, Some(3));
        batches.push(line.batch.clone().unwrap());
    }
    assert!(batches.iter().all(|b| b == &batches[0]), "{batches:?}");

    // Soft-deleted, restored, deleted for good: each its own action.
    Invoice::query()
        .where_eq("id", ids[0])
        .soft_delete(&db)
        .await
        .unwrap();
    Invoice::query()
        .where_eq("id", ids[0])
        .restore(&db)
        .await
        .unwrap();
    Invoice::query()
        .where_eq("id", ids[1])
        .delete(&db)
        .await
        .unwrap();
    let first: Vec<String> = history::lines(&db, "invoices", &ids[0].to_string(), None, 3)
        .await
        .unwrap()
        .into_iter()
        .map(|l| l.action)
        .collect();
    assert_eq!(first, ["restored", "deleted", "updated"]);
    let second = &history::lines(&db, "invoices", &ids[1].to_string(), None, 1)
        .await
        .unwrap()[0];
    assert_eq!(second.action, "deleted");
    assert_eq!(second.batch, None);
}

#[tokio::test]
async fn prune_takes_the_old_lines_away() {
    let db = db("prune").await;
    let mut a = invoice("C-1");
    a.insert(&db).await.unwrap();
    assert_eq!(history::prune(&db, 3600).await.unwrap(), 0);
    assert_eq!(history::prune(&db, -10).await.unwrap(), 1);
    assert!(history::lines(&db, "invoices", &a.id.to_string(), None, 25)
        .await
        .unwrap()
        .is_empty());
}

#[derive(Model, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[model(table = "notes", history, title = "heading")]
struct Note {
    id: i64,
    heading: String,
    body: String,
}

async fn with_notes(db: &Database) {
    sqlx::raw_sql(
        "CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT, heading TEXT NOT NULL, body TEXT NOT NULL)",
    )
    .execute(db.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn a_line_names_its_record() {
    let db = db("title").await;
    // `number` by default; a deleted record's line still has it.
    let mut a = invoice("A-7");
    a.insert(&db).await.unwrap();
    a.number = "A-8".into();
    a.update(&db).await.unwrap();
    Invoice::query()
        .where_eq("id", a.id)
        .delete(&db)
        .await
        .unwrap();
    let lines = history::lines(&db, "invoices", &a.id.to_string(), None, 25)
        .await
        .unwrap();
    let titles: Vec<_> = lines.iter().map(|l| l.title.as_deref()).collect();
    assert_eq!(titles, [Some("A-8"), Some("A-8"), Some("A-7")]);
    assert_eq!(lines[0].model, "invoices");
    assert_eq!(lines[0].record, a.id.to_string());

    // `title = "heading"`, named.
    with_notes(&db).await;
    let mut n = Note {
        id: 0,
        heading: "Call back".into(),
        body: "".into(),
    };
    n.insert(&db).await.unwrap();
    let line = &history::lines(&db, "notes", &n.id.to_string(), None, 1)
        .await
        .unwrap()[0];
    assert_eq!(line.title.as_deref(), Some("Call back"));
}

#[tokio::test]
async fn the_activity_across_records() {
    let db = db("activity").await;
    with_notes(&db).await;
    let ada = Actor {
        id: Some("7".into()),
        name: "Ada".into(),
    };
    let grace = Actor {
        id: Some("9".into()),
        name: "Grace".into(),
    };
    let mut ids = Vec::new();
    for n in ["D-1", "D-2", "D-3"] {
        let mut i = invoice(n);
        history::acting(Some(ada.clone()), i.insert(&db))
            .await
            .unwrap();
        ids.push(i.id);
    }
    // A set of three: one line in the activity.
    history::acting(
        Some(grace.clone()),
        Invoice::query()
            .where_in("id", ids.clone())
            .update(&db, &[("status", "paid".into())]),
    )
    .await
    .unwrap();
    let mut note = Note {
        id: 0,
        heading: "N".into(),
        body: "".into(),
    };
    history::acting(Some(grace.clone()), note.insert(&db))
        .await
        .unwrap();

    let both = history::ActivityFilter {
        models: vec!["invoices".into(), "notes".into()],
        ..Default::default()
    };
    let all = history::activity(&db, &both, None, 25).await.unwrap();
    let seen: Vec<(&str, &str, Option<i64>)> = all
        .iter()
        .map(|l| (l.model.as_str(), l.action.as_str(), l.batch_size))
        .collect();
    assert_eq!(
        seen,
        [
            ("notes", "created", None),
            ("invoices", "updated", Some(3)),
            ("invoices", "created", None),
            ("invoices", "created", None),
            ("invoices", "created", None),
        ]
    );

    // The batch's rows, in order.
    let rows = history::batch(&db, all[1].batch.as_deref().unwrap(), None, 1000)
        .await
        .unwrap();
    let records: Vec<String> = rows.iter().map(|l| l.record.clone()).collect();
    assert_eq!(
        records,
        ids.iter().map(|i| i.to_string()).collect::<Vec<_>>()
    );

    // By who, what, which model; a page at a time.
    let graces = history::ActivityFilter {
        user: Some("9".into()),
        ..both.clone()
    };
    assert_eq!(
        history::activity(&db, &graces, None, 25)
            .await
            .unwrap()
            .len(),
        2
    );
    let created_invoices = history::ActivityFilter {
        models: vec!["invoices".into()],
        actions: vec!["created".into()],
        ..Default::default()
    };
    assert_eq!(
        history::activity(&db, &created_invoices, None, 25)
            .await
            .unwrap()
            .len(),
        3
    );
    let page = history::activity(&db, &both, Some(all[1].id), 2)
        .await
        .unwrap();
    assert_eq!(
        page.iter().map(|l| l.id).collect::<Vec<_>>(),
        [all[2].id, all[3].id]
    );
    let future = history::ActivityFilter {
        since: Some(i64::MAX / 2),
        ..both.clone()
    };
    assert!(history::activity(&db, &future, None, 25)
        .await
        .unwrap()
        .is_empty());
    // No models: nothing, not everything.
    assert!(history::activity(&db, &Default::default(), None, 25)
        .await
        .unwrap()
        .is_empty());

    // The users who wrote them.
    let users = history::users(&db, &both.models).await.unwrap();
    assert_eq!(users, [ada, grace.clone()]);
    assert_eq!(
        history::users(&db, &["notes".into()]).await.unwrap(),
        [grace]
    );
}

#[tokio::test]
async fn a_line_put_back() {
    let db = db("putback").await;
    let ada = Actor {
        id: Some("7".into()),
        name: "Ada".into(),
    };
    let grace = Actor {
        id: Some("9".into()),
        name: "Grace".into(),
    };
    let mut a = invoice("P-1");
    a.insert(&db).await.unwrap();
    a.status = "paid".into();
    a.amount = 5;
    history::acting(Some(ada.clone()), a.update(&db))
        .await
        .unwrap();
    let changed = history::lines(&db, "invoices", &a.id.to_string(), None, 1)
        .await
        .unwrap()[0]
        .clone();
    // Grace changes the amount after.
    a.amount = 7;
    history::acting(Some(grace.clone()), a.update(&db))
        .await
        .unwrap();

    // The status goes back; the amount is Grace's now, and stays.
    let done = history::acting(
        Some(ada.clone()),
        Invoice::query().put_back(&db, a.id, changed.id, &[]),
    )
    .await
    .unwrap();
    assert_eq!(done.put_back, ["status"]);
    assert_eq!(done.skipped["amount"].by, Some(grace.clone()));
    let now = Invoice::find(&db, a.id).await.unwrap().unwrap();
    assert_eq!((now.status.as_str(), now.amount), ("open", 7));

    // The putting back is a line of its own, that says which.
    let newest = &history::lines(&db, "invoices", &a.id.to_string(), None, 1)
        .await
        .unwrap()[0];
    assert_eq!(newest.put_back, Some(changed.id));
    assert_eq!(newest.user, Some(ada));
    assert_eq!(
        serde_json::Value::Object(newest.changes.clone()),
        json!({ "status": ["paid", "open"] })
    );

    // Again: nothing left to put back. Another record's line: refused.
    let again = Invoice::query()
        .put_back(&db, a.id, changed.id, &[])
        .await
        .unwrap();
    assert!(again.put_back.is_empty());
    let mut b = invoice("P-2");
    b.insert(&db).await.unwrap();
    assert!(Invoice::query()
        .put_back(&db, b.id, changed.id, &[])
        .await
        .is_err());
}

#[tokio::test]
async fn a_batch_put_back() {
    let db = db("putbackmany").await;
    let grace = Actor {
        id: Some("9".into()),
        name: "Grace".into(),
    };
    let mut ids = Vec::new();
    for (n, status) in [("Q-1", "open"), ("Q-2", "sent"), ("Q-3", "open")] {
        let mut i = invoice(n);
        i.status = status.into();
        i.insert(&db).await.unwrap();
        ids.push(i.id);
    }
    Invoice::query()
        .where_in("id", ids.clone())
        .update(&db, &[("status", "paid".into())])
        .await
        .unwrap();
    let batch = history::lines(&db, "invoices", &ids[0].to_string(), None, 1)
        .await
        .unwrap()[0]
        .batch
        .clone()
        .unwrap();
    // Grace changes the third after.
    history::acting(
        Some(grace),
        Invoice::query()
            .where_eq("id", ids[2])
            .update(&db, &[("status", "void".into())]),
    )
    .await
    .unwrap();

    let done = Invoice::query().put_back_batch(&db, &batch).await.unwrap();
    assert_eq!(done.put_back, 2);
    assert_eq!(
        done.failed.get(&ids[2].to_string()).map(String::as_str),
        Some("Grace changed it since.")
    );
    let statuses: Vec<String> = Invoice::query()
        .where_in("id", ids.clone())
        .order_by("id")
        .get(&db)
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.status)
        .collect();
    // Each to its own value from before.
    assert_eq!(statuses, ["open", "sent", "void"]);
    // Under one new batch.
    let first = &history::lines(&db, "invoices", &ids[0].to_string(), None, 1)
        .await
        .unwrap()[0];
    let second = &history::lines(&db, "invoices", &ids[1].to_string(), None, 1)
        .await
        .unwrap()[0];
    assert!(first.batch.is_some() && first.batch != Some(batch));
    assert_eq!(first.batch, second.batch);
    assert!(first.put_back.is_some());
}
