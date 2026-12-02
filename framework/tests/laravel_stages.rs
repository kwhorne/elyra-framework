//! RFC 0107 against a real Laravel app (scripts/laravel-backend.sh): a
//! customer's stage, *New → In progress → Waiting / Signed / Solved*.
//! The ways between them, kept on the move and on the update alike; a stage
//! that needs the approval (*Signed*) and one that needs the policy's
//! `close` (*Solved*, closed); the list's `stage` filter and the counts; a
//! solved customer out of its handler's inbox; and the handler told of a
//! move. Skipped unless `ELYRA_LARAVEL_URL` says where the app is; CI
//! starts one.
#![cfg(feature = "backend")]

use elyra::auth::Auth;
use elyra::backend::Backend;
use elyra::testing::TestApp;
use elyra::{command, commands, App, Ctx, Page};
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
async fn customers_index(ctx: Ctx, query: Value) -> elyra::Result<Page<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/customers")
        .query(&query)
        .json()
        .await?)
}

#[command]
async fn customers_stages(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/stages/customers")
        .json()
        .await?)
}

#[command]
async fn customers_stage(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/stage"))
        .json()
        .await?)
}

#[command]
async fn customers_move(ctx: Ctx, id: i64, to: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/stage"))
        .body(&json!({ "to": to }))
        .json()
        .await?)
}

#[command]
async fn customers_ask(ctx: Ctx, id: i64, person: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/approval"))
        .body(&json!({ "person": person }))
        .json()
        .await?)
}

#[command]
async fn customers_approve(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/approval/approve"))
        .body(&json!({}))
        .json()
        .await?)
}

#[command]
async fn inbox_index(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx.get::<Backend>().get("/api/elyra/inbox").json().await?)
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
        customers_update,
        customers_index,
        customers_stages,
        customers_stage,
        customers_move,
        customers_ask,
        customers_approve,
        inbox_index,
        notifications_index
    ]))
}

async fn sign_in(url: &str, email: &str) -> (TestApp, String) {
    let app = app(url);
    let user = app.get::<Auth>().sign_in(email, "secret").await.unwrap();
    let id = match &user["id"] {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    (app, id)
}

/// The keys of a stage answer's `next`.
fn next(state: &Value) -> Vec<String> {
    state["next"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["key"].as_str().unwrap().to_string())
        .collect()
}

/// This run's customers in any of `states`, by name.
async fn in_stage(app: &TestApp, search: &str, states: Value) -> Vec<String> {
    let page: Page<Value> = app
        .invoke_ok(
            "customers_index",
            (json!({ "search": search, "filters": { "stage": states }, "sort": "name" }),),
        )
        .await;
    let mut names: Vec<String> = page
        .data
        .iter()
        .map(|c| {
            c["name"]
                .as_str()
                .unwrap()
                .rsplit(' ')
                .next()
                .unwrap()
                .to_string()
        })
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn stages_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let (ada, _) = sign_in(&url, "ada@example.com").await;
    let (bob, bob_id) = sign_in(&url, "bob@example.com").await;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = format!("Stage{stamp}");
    let make = |name: &str| {
        json!({
            "name": format!("{run} {name}"),
            "email": format!("{}-{}@example.com", run.to_lowercase(), name.to_lowercase()),
            "handler_id": bob_id,
        })
    };

    // The model's stages, in order, labelled.
    let stages: Value = ada.invoke_ok("customers_stages", ()).await;
    let keys: Vec<&str> = stages["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["new", "open", "waiting", "signed", "solved"]);
    assert_eq!(stages["stages"][1]["label"], "In progress");
    assert_eq!(stages["stages"][4]["closed"], true);

    // A new customer starts as the first stage; another is refused.
    let one: Value = ada.invoke_ok("customers_store", (make("One"),)).await;
    let id = one["id"].as_i64().unwrap();
    assert_eq!(one["stage"], "new", "{one}");
    let mut other = make("Other");
    other["stage"] = json!("solved");
    let refused = ada.invoke_err("customers_store", (other,)).await;
    assert!(refused.contains("starts as New"), "{refused}");

    // Where it may go: Ada, from New, only In progress; Bob (who may not
    // change customers) nowhere.
    let state: Value = ada.invoke_ok("customers_stage", (id,)).await;
    assert_eq!(state["stage"], "new");
    assert_eq!(state["label"], "New");
    assert_eq!(next(&state), ["open"]);
    let state: Value = bob.invoke_ok("customers_stage", (id,)).await;
    assert!(next(&state).is_empty(), "{state}");

    // The ways: New can't go to Solved, by the move or by the update.
    let refused = ada
        .invoke_err("customers_move", (id, "solved".to_string()))
        .await;
    assert!(refused.contains("New can't go to Solved"), "{refused}");
    let refused = ada
        .invoke_err("customers_update", (id, json!({ "stage": "solved" })))
        .await;
    assert!(refused.contains("New can't go to Solved"), "{refused}");
    let refused = ada
        .invoke_err("customers_move", (id, "lost".to_string()))
        .await;
    assert!(refused.contains("isn't a stage"), "{refused}");
    // Bob may not move it.
    let refused = bob
        .invoke_err("customers_move", (id, "open".to_string()))
        .await;
    assert!(refused.contains("may not change customers"), "{refused}");

    // In progress; then Signed needs the approval.
    let moved: Value = ada
        .invoke_ok("customers_move", (id, "open".to_string()))
        .await;
    assert_eq!(moved["stage"], "open", "{moved}");
    assert_eq!(moved["label"], "In progress");
    // Signed isn't offered before it's approved.
    assert_eq!(next(&moved), ["waiting", "solved"], "{moved}");
    let refused = ada
        .invoke_err("customers_move", (id, "signed".to_string()))
        .await;
    assert!(refused.contains("Not approved yet"), "{refused}");
    // Bob, its handler and watcher, is told of the move.
    let list: Value = bob.invoke_ok("notifications_index", ()).await;
    let told: Vec<&Value> = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| {
            n["data"]["title"]
                .as_str()
                .unwrap_or_default()
                .contains(&format!("{run} One"))
        })
        .collect();
    assert!(
        told.iter().any(|n| n["data"]["title"]
            == format!("Ada moved customer {run} One to In progress")
            && n["data"]["body"] == "New → In progress"),
        "{told:?}"
    );

    // Approved by Bob, it may be Signed; the move doesn't undo the approval.
    let _: Value = ada.invoke_ok("customers_ask", (id, bob_id.clone())).await;
    let _: Value = bob.invoke_ok("customers_approve", (id,)).await;
    let state: Value = ada.invoke_ok("customers_stage", (id,)).await;
    assert!(next(&state).contains(&"signed".to_string()), "{state}");
    let moved: Value = ada
        .invoke_ok("customers_move", (id, "signed".to_string()))
        .await;
    assert_eq!(moved["stage"], "signed");
    assert_eq!(next(&moved), ["solved"]);

    // A second customer, waiting; the list's filter by stage.
    let two: Value = ada.invoke_ok("customers_store", (make("Two"),)).await;
    let two = two["id"].as_i64().unwrap();
    let _: Value = ada
        .invoke_ok("customers_move", (two, "open".to_string()))
        .await;
    let _: Value = ada
        .invoke_ok("customers_update", (two, json!({ "stage": "waiting" })))
        .await;
    assert_eq!(in_stage(&ada, &run, json!(["waiting"])).await, ["Two"]);
    assert_eq!(in_stage(&ada, &run, json!(["_open"])).await, ["One", "Two"]);
    assert!(in_stage(&ada, &run, json!(["_closed"])).await.is_empty());

    // Both in Bob's inbox, while open.
    let inbox: Value = bob.invoke_ok("inbox_index", ()).await;
    let mine = |inbox: &Value| -> Vec<String> {
        inbox["assigned"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|i| i["title"].as_str())
            .filter(|t| t.starts_with(&run))
            .map(|t| t.rsplit(' ').next().unwrap().to_string())
            .collect()
    };
    let mut both = mine(&inbox);
    both.sort();
    assert_eq!(both, ["One", "Two"], "{inbox}");

    // Solved (closed): by who may close it; out of the inbox.
    let moved: Value = ada
        .invoke_ok("customers_move", (id, "solved".to_string()))
        .await;
    assert_eq!(moved["closed"], true, "{moved}");
    assert_eq!(next(&moved), ["open"]);
    assert_eq!(in_stage(&ada, &run, json!(["_closed"])).await, ["One"]);
    assert_eq!(
        in_stage(&ada, &run, json!(["solved", "waiting"])).await,
        ["One", "Two"]
    );
    let inbox: Value = bob.invoke_ok("inbox_index", ()).await;
    assert_eq!(mine(&inbox), ["Two"], "{inbox}");

    // The counts: at least this run's, in their stages.
    let stages: Value = ada.invoke_ok("customers_stages", ()).await;
    assert!(
        stages["counts"]["solved"].as_i64().unwrap() >= 1,
        "{stages}"
    );
    assert!(
        stages["counts"]["waiting"].as_i64().unwrap() >= 1,
        "{stages}"
    );
    assert!(stages["counts"]["new"].is_i64(), "{stages}");
}
