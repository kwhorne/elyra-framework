//! RFC 0090 against a real Laravel app (scripts/laravel-backend.sh): the
//! app's activity, `Route::elyraActivity()` over the package's history:
//! every customer's lines in one place, a set as one line that opens to
//! its rows, a deleted record by its title, filtered by who and what, and
//! none for a user whose `viewAny` says no; and the comments beside the
//! lines (RFC 0093), by their title, filtered as the lines are.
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
async fn customers_comment(ctx: Ctx, id: i64, body: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/comments"))
        .body(&json!({ "body": body }))
        .json()
        .await?)
}

/// What `make:activity --backend` generates for models with comments.
#[command]
async fn activity_comments(ctx: Ctx, query: Value) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/activity/comments")
        .query(&query)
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
        activity_users,
        customers_comment,
        activity_comments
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

#[tokio::test]
async fn comments_in_the_activity_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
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
    let made: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": format!("Talked about {stamp}"),
                "email": format!("talk-{stamp}@example.com"),
            }),),
        )
        .await;
    let id = made["id"].as_i64().unwrap();
    let record = id.to_string();
    let first: Value = ada
        .invoke_ok(
            "customers_comment",
            (id, "First, about the address.".to_string()),
        )
        .await;
    let second: Value = ada
        .invoke_ok("customers_comment", (id, "Second.".to_string()))
        .await;
    assert_eq!(first["title"], format!("Talked about {stamp}"), "{first}");

    // Newest first, named by the resource, a page before a comment's id.
    let query = json!({ "models": ["customers"], "since": since });
    let found: Vec<Value> = ada.invoke_ok("activity_comments", (query.clone(),)).await;
    let mine: Vec<&Value> = found
        .iter()
        .filter(|c| c["record"].as_str() == Some(record.as_str()))
        .collect();
    assert_eq!(mine.len(), 2, "{found:?}");
    assert_eq!(mine[0]["id"], second["id"]);
    assert_eq!(mine[0]["model"], "customers");
    assert_eq!(mine[1]["title"], format!("Talked about {stamp}"));
    let older: Vec<Value> = ada
        .invoke_ok(
            "activity_comments",
            (json!({ "models": ["customers"], "since": since, "before": second["id"] }),),
        )
        .await;
    assert!(older.iter().any(|c| c["id"] == first["id"]));
    assert!(!older.iter().any(|c| c["id"] == second["id"]));

    // By who and what: Ada's are hers; asking only for updates is none.
    let hers: Vec<Value> = ada
        .invoke_ok(
            "activity_comments",
            (json!({ "models": ["customers"], "since": since, "user": ada_id }),),
        )
        .await;
    assert!(hers.iter().any(|c| c["id"] == second["id"]));
    let updates: Vec<Value> = ada
        .invoke_ok(
            "activity_comments",
            (json!({ "models": ["customers"], "since": since, "actions": ["updated"] }),),
        )
        .await;
    assert!(updates.is_empty(), "{updates:?}");
    let commented: Vec<Value> = ada
        .invoke_ok(
            "activity_comments",
            (json!({ "models": ["customers"], "since": since, "actions": ["commented"] }),),
        )
        .await;
    assert!(commented.iter().any(|c| c["id"] == second["id"]));

    // The authors are among the people to filter by.
    let people: Vec<Value> = ada.invoke_ok("activity_users", ()).await;
    assert!(
        people.iter().any(|p| p["id"] == json!(ada_id)),
        "{people:?}"
    );
}
