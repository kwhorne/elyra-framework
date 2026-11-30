//! RFC 0090 against a real Laravel app (scripts/laravel-backend.sh): the
//! app's activity, `Route::elyraActivity()` over the package's history:
//! every customer's lines in one place, a set as one line that opens to
//! its rows, a deleted record by its title, filtered by who and what, and
//! none for a user whose `viewAny` says no.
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
async fn customers_destroy_many(ctx: Ctx, ids: Vec<i64>) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .delete("/api/customers")
        .body(&json!({ "ids": ids }))
        .json()
        .await?)
}

/// What `make:activity --backend` generates.
#[command]
async fn activity_index(ctx: Ctx, query: Value) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/activity")
        .query(&query)
        .json()
        .await?)
}

#[command]
async fn activity_batch(ctx: Ctx, batch: String) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/elyra/activity/batches/{batch}"))
        .json()
        .await?)
}

#[command]
async fn activity_users(ctx: Ctx) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/activity/users")
        .json()
        .await?)
}

fn app(url: &str) -> TestApp {
    TestApp::new(App::new().backend(Backend::new(url)).commands(commands![
        customers_store,
        customers_update_many,
        customers_destroy_many,
        activity_index,
        activity_batch,
        activity_users
    ]))
}

/// Give or take a permission, as an admin would on the web.
async fn permission(url: &str, email: &str, permission: &str, revoke: bool) {
    let admin = app(url);
    admin
        .get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
    let _: Value = admin
        .get::<Backend>()
        .post("/api/test/permissions")
        .body(&json!({ "email": email, "permission": permission, "revoke": revoke }))
        .json()
        .await
        .unwrap();
}

#[tokio::test]
async fn the_apps_activity_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    // A run that failed before may have left Bob without it.
    permission(&url, "bob@example.com", "customers.view", false).await;

    let ada = app(&url);
    let me = ada
        .get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
    let ada_id = me["id"].to_string();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let (since, stamp) = (now.as_secs() as i64 - 1, now.as_nanos());
    let mut ids = Vec::new();
    for name in ["A", "B"] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("Activity {name} {stamp}"),
                    "email": format!("{}-activity-{stamp}@example.com", name.to_lowercase()),
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let _: Value = ada
        .invoke_ok(
            "customers_update_many",
            (ids.clone(), json!({ "credit": 70 })),
        )
        .await;
    let _: Value = ada
        .invoke_ok("customers_destroy_many", (vec![ids[0]],))
        .await;

    // Ours, newest first: the delete, the set as one line, the two made.
    let mine = |lines: &[Value]| -> Vec<Value> {
        lines
            .iter()
            .filter(|l| ids.iter().any(|id| l["record"] == json!(id.to_string())))
            .cloned()
            .collect()
    };
    let query = json!({ "since": since, "user": ada_id, "models": ["customers"] });
    let lines: Vec<Value> = ada.invoke_ok("activity_index", (query.clone(),)).await;
    let ours = mine(&lines);
    let seen: Vec<(&str, Option<i64>)> = ours
        .iter()
        .map(|l| (l["action"].as_str().unwrap(), l["batch_size"].as_i64()))
        .collect();
    assert_eq!(
        seen,
        [
            ("deleted", None),
            ("updated", Some(2)),
            ("created", None),
            ("created", None)
        ],
        "{ours:#?}"
    );
    // A line names its record, a deleted one too, by the resource's name.
    assert_eq!(ours[0]["model"], "customers");
    assert_eq!(ours[0]["title"], format!("Activity A {stamp}"));
    assert_eq!(ours[0]["user"]["name"], "Ada");

    // The set opens to its rows, in the order written.
    let rows: Vec<Value> = ada
        .invoke_ok(
            "activity_batch",
            (ours[1]["batch"].as_str().unwrap().to_string(),),
        )
        .await;
    let records: Vec<&Value> = rows.iter().map(|l| &l["record"]).collect();
    assert_eq!(
        records,
        [&json!(ids[0].to_string()), &json!(ids[1].to_string())]
    );
    assert_eq!(rows[1]["changes"], json!({ "credit": [0, 70] }));

    // What: only the deletes; a page after the newest.
    let mut deletes = query.clone();
    deletes["actions"] = json!(["deleted"]);
    let only: Vec<Value> = ada.invoke_ok("activity_index", (deletes,)).await;
    assert_eq!(mine(&only).len(), 1);
    assert!(only.iter().all(|l| l["action"] == "deleted"));
    let mut after = query.clone();
    after["before"] = ours[0]["id"].clone();
    let older: Vec<Value> = ada.invoke_ok("activity_index", (after,)).await;
    assert_eq!(mine(&older).len(), 3);

    // Who: Ada is among the users.
    let users: Vec<Value> = ada.invoke_ok("activity_users", ()).await;
    assert!(users.iter().any(|u| u["name"] == "Ada"), "{users:?}");

    // Bob sees it while he may list customers, and nothing once he may not.
    let bob = app(&url);
    bob.get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let seen: Vec<Value> = bob.invoke_ok("activity_index", (query.clone(),)).await;
    assert_eq!(mine(&seen).len(), 4);
    permission(&url, "bob@example.com", "customers.view", true).await;
    let none: Vec<Value> = bob.invoke_ok("activity_index", (query.clone(),)).await;
    let no_users: Vec<Value> = bob.invoke_ok("activity_users", ()).await;
    permission(&url, "bob@example.com", "customers.view", false).await;
    assert!(none.is_empty(), "{none:?}");
    assert!(no_users.is_empty(), "{no_users:?}");
}
