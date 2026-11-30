//! RFC 0089 against a real Laravel app (scripts/laravel-backend.sh): a
//! customer's history, kept by the package's `ElyraHistory` and read with
//! `Route::elyraHistory()`: each write a line by its user, a set of many
//! rows' lines under one batch, a delete and a restore, a page at a time.
//! Skipped unless `ELYRA_LARAVEL_URL` says where the app is; CI starts one.
#![cfg(feature = "backend")]

use elyra::auth::Auth;
use elyra::backend::Backend;
use elyra::testing::TestApp;
use elyra::{command, commands, App, Ctx};
use serde::Serialize;
use serde_json::{json, Value};

#[command]
async fn customers_store(ctx: Ctx, input: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post("/api/customers")
        .body(&input)
        .resource()
        .await?)
}

#[command]
async fn customers_update(ctx: Ctx, id: i64, input: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .put(format!("/api/customers/{id}"))
        .body(&input)
        .resource()
        .await?)
}

#[command]
async fn customers_update_many(ctx: Ctx, ids: Vec<i64>, values: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .patch("/api/customers")
        .body(&json!({ "ids": ids, "values": values }))
        .json()
        .await?)
}

#[command]
async fn customers_destroy_many(ctx: Ctx, ids: Vec<i64>) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .delete("/api/customers")
        .body(&json!({ "ids": ids }))
        .json()
        .await?)
}

#[command]
async fn customers_restore_many(ctx: Ctx, ids: Vec<i64>) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post("/api/customers/restore")
        .body(&json!({ "ids": ids }))
        .json()
        .await?)
}

/// What `make:resource --backend --history` generates.
#[command]
async fn customers_history(ctx: Ctx, id: i64, before: Option<i64>) -> elyra::Result<Vec<Value>> {
    #[derive(Serialize)]
    struct Before {
        before: Option<i64>,
    }
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/history"))
        .query(&Before { before })
        .json()
        .await?)
}

fn app(url: &str) -> TestApp {
    TestApp::new(App::new().backend(Backend::new(url)).commands(commands![
        customers_store,
        customers_update,
        customers_update_many,
        customers_destroy_many,
        customers_restore_many,
        customers_history
    ]))
}

fn actions(lines: &[Value]) -> Vec<&str> {
    lines
        .iter()
        .map(|l| l["action"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn a_customers_history_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let ada = app(&url);
    ada.get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let mut ids = Vec::new();
    for name in ["A", "B"] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("History {name} {stamp}"),
                    "email": format!("{}-history-{stamp}@example.com", name.to_lowercase()),
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let (a, b) = (ids[0], ids[1]);

    // One write, then a set of both, a delete and a restore.
    let _: Value = ada
        .invoke_ok(
            "customers_update",
            (a, json!({ "name": format!("History A2 {stamp}") })),
        )
        .await;
    let set: Value = ada
        .invoke_ok(
            "customers_update_many",
            (ids.clone(), json!({ "credit": 50 })),
        )
        .await;
    assert_eq!(set["updated"], 2, "{set}");
    let _: Value = ada.invoke_ok("customers_destroy_many", (vec![a],)).await;
    let _: Value = ada.invoke_ok("customers_restore_many", (vec![a],)).await;

    let lines: Vec<Value> = ada.invoke_ok("customers_history", (a, None::<i64>)).await;
    assert_eq!(
        actions(&lines),
        ["restored", "deleted", "updated", "updated", "created"],
        "{lines:#?}"
    );
    for line in &lines {
        assert_eq!(line["user"]["name"], "Ada", "{line}");
        assert!(line["at"].as_i64().unwrap() > 1_700_000_000, "{line}");
    }

    // The set: its change, and the batch it shares with B's line.
    assert_eq!(
        lines[2]["changes"],
        json!({ "credit": [0, 50] }),
        "{lines:#?}"
    );
    assert_eq!(lines[2]["batch_size"], 2);
    let batch = lines[2]["batch"].as_str().unwrap().to_string();
    let of_b: Vec<Value> = ada.invoke_ok("customers_history", (b, None::<i64>)).await;
    assert_eq!(actions(&of_b), ["updated", "created"], "{of_b:#?}");
    assert_eq!(of_b[0]["batch"], batch.as_str());

    // One write alone: no batch, only what changed.
    assert_eq!(
        lines[3]["changes"],
        json!({ "name": [format!("History A {stamp}"), format!("History A2 {stamp}")] })
    );
    assert_eq!(lines[3]["batch"], Value::Null);

    // Created: every field from nothing, but not the bookkeeping or the
    // hidden ones.
    let created = lines[4]["changes"].as_object().unwrap();
    assert_eq!(
        created["email"],
        json!([null, format!("a-history-{stamp}@example.com")])
    );
    for left_out in ["created_at", "updated_at", "contract_path", "contract"] {
        assert!(!created.contains_key(left_out), "{left_out}: {created:?}");
    }

    // A page at a time: before the newest, the rest.
    let older: Vec<Value> = ada
        .invoke_ok("customers_history", (a, lines[0]["id"].as_i64()))
        .await;
    assert_eq!(
        actions(&older),
        ["deleted", "updated", "updated", "created"]
    );

    // Bob, who may view customers, sees it too; a customer that isn't there
    // has no history.
    let bob = app(&url);
    bob.get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let seen: Vec<Value> = bob.invoke_ok("customers_history", (a, None::<i64>)).await;
    assert_eq!(seen.len(), 5);
    let gone = bob
        .invoke_err("customers_history", (i64::MAX / 2, None::<i64>))
        .await;
    assert!(gone.contains("not found"), "{gone}");
}
