//! RFC 0096 against a real Laravel app (scripts/laravel-backend.sh): a
//! customer's handler, a person field: picked from the people
//! (`Route::elyraPeople()`), told when given it (`ElyraAssignments`), not
//! when they give it to themselves, once for a change to many, and named in
//! the history's lines.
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

/// What `make:resource --backend` generates for a person field.
#[command]
async fn people_index(ctx: Ctx, query: Value) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/people")
        .query(&query)
        .json()
        .await?)
}

#[command]
async fn notifications_index(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/notifications")
        .json()
        .await?)
}

fn app(url: &str) -> TestApp {
    TestApp::new(App::new().backend(Backend::new(url)).commands(commands![
        customers_store,
        customers_update_many,
        customers_history,
        people_index,
        notifications_index
    ]))
}

/// The assignment notices, newest first.
async fn assigned(app: &TestApp) -> Vec<Value> {
    let list: Value = app.invoke_ok("notifications_index", ()).await;
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["data"]["action"] == "assigned")
        .cloned()
        .collect()
}

/// The notices in `after` that weren't in `before`.
fn new(before: &[Value], after: &[Value]) -> Vec<Value> {
    after
        .iter()
        .filter(|n| !before.iter().any(|b| b["id"] == n["id"]))
        .cloned()
        .collect()
}

#[tokio::test]
async fn a_customers_handler_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let ada = app(&url);
    let ada_user = ada
        .get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
    let ada_id = ada_user["id"].to_string();
    let bob = app(&url);
    let bob_user = bob
        .get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let bob_id = bob_user["id"].to_string();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    // The people: by search, and by their ids.
    let found: Vec<Value> = ada
        .invoke_ok("people_index", (json!({ "search": "bo" }),))
        .await;
    assert_eq!(found, [json!({ "id": bob_id, "name": "Bob" })]);
    let named: Vec<Value> = ada
        .invoke_ok("people_index", (json!({ "ids": [bob_id, ada_id] }),))
        .await;
    assert_eq!(named.len(), 2, "{named:?}");

    // Ada gives Bob a customer: he's told; one she takes herself tells no one.
    let before = assigned(&bob).await;
    let mine_before = assigned(&ada).await;
    let given: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": format!("Handled {stamp}"),
                "email": format!("handled-{stamp}@example.com"),
                "handler_id": bob_id,
            }),),
        )
        .await;
    let id = given["id"].as_i64().unwrap();
    let told = new(&before, &assigned(&bob).await);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        told[0]["data"]["title"],
        format!("Ada assigned you customer Handled {stamp}")
    );
    assert_eq!(told[0]["data"]["url"], format!("/customers/{id}"));
    let _: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": format!("Hers {stamp}"),
                "email": format!("hers-{stamp}@example.com"),
                "handler_id": ada_id,
            }),),
        )
        .await;
    assert!(new(&mine_before, &assigned(&ada).await).is_empty());

    // The history names him.
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (id,)).await;
    let created = lines.iter().find(|l| l["action"] == "created").unwrap();
    assert_eq!(created["changes"]["handler_id"][1], json!(bob_id));
    assert_eq!(created["names"][&bob_id], "Bob", "{created}");

    // Two at once: one notice.
    let mut ids = Vec::new();
    for n in 1..=2 {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("Batch {n} {stamp}"),
                    "email": format!("batch-{n}-{stamp}@example.com"),
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let before = assigned(&bob).await;
    let _: Value = ada
        .invoke_ok(
            "customers_update_many",
            (ids, json!({ "handler_id": bob_id })),
        )
        .await;
    let told = new(&before, &assigned(&bob).await);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0]["data"]["title"], "Ada assigned you 2 customers");
    assert_eq!(told[0]["data"]["count"], 2);
    assert_eq!(told[0]["data"]["url"], "/customers");
}
