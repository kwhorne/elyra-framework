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
