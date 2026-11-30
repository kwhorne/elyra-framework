//! RFC 0091 against a real Laravel app (scripts/laravel-backend.sh): a
//! value put back from a customer's history, through the package's
//! `Route::elyraHistory()`: a line's fields back, one changed since left
//! as it is with who, a batch's rows each to its own value, and a user
//! whose `update` policy says no refused.
//! Skipped unless `ELYRA_LARAVEL_URL` says where the app is; CI starts one.
#![cfg(feature = "backend")]

use elyra::auth::Auth;
use elyra::backend::Backend;
use elyra::testing::TestApp;
use elyra::{command, commands, App, Ctx};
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
async fn customers_show(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}"))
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
async fn customers_history(ctx: Ctx, id: i64) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/history"))
        .json()
        .await?)
}

/// What `make:resource --backend --history` generates.
#[command]
async fn customers_put_back(
    ctx: Ctx,
    id: i64,
    line: i64,
    fields: Vec<String>,
) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/history/{line}/put-back"))
        .body(&json!({ "fields": fields }))
        .json()
        .await?)
}

#[command]
async fn customers_put_back_batch(ctx: Ctx, batch: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/history/batches/{batch}/put-back"))
        .json()
        .await?)
}

fn app(url: &str) -> TestApp {
    TestApp::new(App::new().backend(Backend::new(url)).commands(commands![
        customers_store,
        customers_show,
        customers_update,
        customers_update_many,
        customers_history,
        customers_put_back,
        customers_put_back_batch
    ]))
}

#[tokio::test]
async fn a_value_put_back_over_laravel() {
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
                    "name": format!("PutBack {name} {stamp}"),
                    "email": format!("{}-putback-{stamp}@example.com", name.to_lowercase()),
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let (a, b) = (ids[0], ids[1]);
    let name = |s: &str| format!("PutBack {s} {stamp}");

    // A's name changed, and put back.
    let _: Value = ada
        .invoke_ok("customers_update", (a, json!({ "name": name("A2") })))
        .await;
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (a,)).await;
    let changed = lines[0]["id"].as_i64().unwrap();
    let done: Value = ada
        .invoke_ok("customers_put_back", (a, changed, Vec::<String>::new()))
        .await;
    assert_eq!(done["put_back"], json!(["name"]), "{done}");
    let now: Value = ada.invoke_ok("customers_show", (a,)).await;
    assert_eq!(now["name"], name("A"));
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (a,)).await;
    assert_eq!(lines[0]["put_back"], changed, "{:?}", lines[0]);
    assert_eq!(lines[0]["changes"]["name"], json!([name("A2"), name("A")]));

    // Changed again after a line: left as it is, and who says so.
    let _: Value = ada
        .invoke_ok("customers_update", (a, json!({ "name": name("A3") })))
        .await;
    let line3 = ada.invoke_ok::<Vec<Value>>("customers_history", (a,)).await[0]["id"]
        .as_i64()
        .unwrap();
    let _: Value = ada
        .invoke_ok("customers_update", (a, json!({ "name": name("A4") })))
        .await;
    let done: Value = ada
        .invoke_ok("customers_put_back", (a, line3, vec!["name".to_string()]))
        .await;
    assert_eq!(done["put_back"], json!([]), "{done}");
    assert_eq!(done["skipped"]["name"]["by"]["name"], "Ada", "{done}");

    // A batch: each row to its own value; one changed since is said.
    let _: Value = ada
        .invoke_ok(
            "customers_update_many",
            (ids.clone(), json!({ "credit": 50 })),
        )
        .await;
    let batch = ada.invoke_ok::<Vec<Value>>("customers_history", (a,)).await[0]["batch"]
        .as_str()
        .unwrap()
        .to_string();
    let _: Value = ada
        .invoke_ok("customers_update_many", (vec![b], json!({ "credit": 60 })))
        .await;

    // Bob may not change customers: refused, row by row.
    let bob = app(&url);
    bob.get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let refused: Value = bob
        .invoke_ok("customers_put_back_batch", (batch.clone(),))
        .await;
    assert_eq!(refused["put_back"], 0, "{refused}");
    assert_eq!(
        refused["failed"][a.to_string()],
        "You may not change customers.",
        "{refused}"
    );
    let err = bob
        .invoke_err("customers_put_back", (a, changed, Vec::<String>::new()))
        .await;
    assert!(!err.is_empty());

    let done: Value = ada.invoke_ok("customers_put_back_batch", (batch,)).await;
    assert_eq!(done["put_back"], 1, "{done}");
    assert_eq!(
        done["failed"][b.to_string()],
        "Ada changed it since.",
        "{done}"
    );
    let a_now: Value = ada.invoke_ok("customers_show", (a,)).await;
    let b_now: Value = ada.invoke_ok("customers_show", (b,)).await;
    assert_eq!(
        (a_now["credit"].clone(), b_now["credit"].clone()),
        (json!(0), json!(60))
    );
}
