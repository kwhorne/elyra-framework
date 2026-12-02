//! RFC 0105 against a real Laravel app (scripts/laravel-backend.sh): Cy is
//! away with Bob deciding in Cy's place. Ada asks Cy to approve a customer;
//! Ada sees who decides, Bob is told and has it in the inbox *for Cy*, and
//! approves it; the row keeps who decided and for whom, the history too.
//! Back, Bob decides nothing of Cy's. Ada (through `elyra.away-for`) sets a
//! colleague away; Bob may not.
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
async fn customers_history(ctx: Ctx, id: i64) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/history"))
        .json()
        .await?)
}

#[command]
async fn customers_approval(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/approval"))
        .json()
        .await?)
}

#[command]
async fn customers_ask_approval(ctx: Ctx, id: i64, person: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/approval"))
        .body(&json!({ "person": person, "note": "" }))
        .json()
        .await?)
}

#[command]
async fn customers_approve(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/approval/approve"))
        .json()
        .await?)
}

/// What `rata make:away --backend` generates.
#[command]
async fn away(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx.get::<Backend>().get("/api/elyra/away").json().await?)
}

#[command]
async fn set_away(ctx: Ctx, input: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .put("/api/elyra/away")
        .body(&input)
        .json()
        .await?)
}

#[command]
async fn back(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .delete("/api/elyra/away")
        .json()
        .await?)
}

#[command]
async fn set_away_for(ctx: Ctx, user: String, input: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .put(format!("/api/elyra/away/{user}"))
        .body(&input)
        .json()
        .await?)
}

#[command]
async fn back_for(ctx: Ctx, user: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .delete(format!("/api/elyra/away/{user}"))
        .json()
        .await?)
}

#[command]
async fn people(ctx: Ctx, ids: Vec<String>) -> elyra::Result<Vec<Value>> {
    #[derive(serde::Serialize)]
    struct Ids {
        ids: Vec<String>,
    }
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/people")
        .query(&Ids { ids })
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
        customers_history,
        customers_approval,
        customers_ask_approval,
        customers_approve,
        away,
        set_away,
        back,
        set_away_for,
        back_for,
        people,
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

/// The titles of `app`'s notifications of `action`.
async fn titles(app: &TestApp, action: &str) -> Vec<String> {
    let list: Value = app.invoke_ok("notifications_index", ()).await;
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["data"]["action"].as_str() == Some(action))
        .map(|n| n["data"]["title"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The items for customer `id` in an inbox's `waiting`.
fn waiting(inbox: &Value, id: i64) -> Vec<Value> {
    let id = id.to_string();
    inbox["waiting"]
        .as_array()
        .unwrap_or_else(|| panic!("no waiting: {inbox}"))
        .iter()
        .filter(|i| i["record"].as_str() == Some(id.as_str()))
        .cloned()
        .collect()
}

async fn customer(ada: &TestApp, name: String) -> i64 {
    let made: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": name,
                "email": format!("{}@example.com", name.to_lowercase().replace(' ', "-")),
            }),),
        )
        .await;
    made["id"].as_i64().unwrap()
}

#[tokio::test]
async fn away_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let (ada, ada_id) = sign_in(&url, "ada@example.com").await;
    let (bob, bob_id) = sign_in(&url, "bob@example.com").await;
    let (cy, cy_id) = sign_in(&url, "cy@example.com").await;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let (secs, nanos) = (stamp.as_secs() as i64, stamp.as_nanos());
    // Whatever an earlier run left.
    let _: Value = cy.invoke_ok("back", ()).await;
    let _: Value = bob.invoke_ok("back", ()).await;

    // Not yourself as your stand-in.
    let refused = cy
        .invoke_err("set_away", (json!({ "stand_in": cy_id }),))
        .await;
    assert!(refused.contains("Someone else"), "{refused}");

    // Cy away for a day, Bob deciding in Cy's place.
    let until = secs + 86_400;
    let set: Value = cy
        .invoke_ok(
            "set_away",
            (json!({ "stand_in": bob_id, "ends_at": until, "note": "Skiing" }),),
        )
        .await;
    assert_eq!(set["away"]["now"], true, "{set}");
    assert_eq!(set["away"]["until"], until);
    assert_eq!(set["away"]["stand_in"]["name"], "Bob");
    let bobs: Value = bob.invoke_ok("away", ()).await;
    assert_eq!(bobs["standing_in_for"][0]["name"], "Cy", "{bobs}");
    assert!(bobs["away"].is_null(), "{bobs}");
    // Bob told once that Cy is away.
    let told = titles(&bob, "away").await;
    assert!(
        told.iter().any(|t| t.starts_with("Cy is away until")),
        "{told:?}"
    );
    // Bob away with Cy in Bob's place, at the same time: nobody would decide.
    let loop_refused = bob
        .invoke_err("set_away", (json!({ "stand_in": cy_id }),))
        .await;
    assert!(loop_refused.contains("away then"), "{loop_refused}");

    // The people picker says so.
    let found: Vec<Value> = ada.invoke_ok("people", (vec![cy_id.clone()],)).await;
    assert_eq!(found[0]["away"]["stand_in"]["name"], "Bob", "{found:?}");

    // Ada asks Cy: Ada sees Cy is away and Bob decides.
    let id = customer(&ada, format!("Away{nanos} One")).await;
    let asked: Value = ada
        .invoke_ok("customers_ask_approval", (id, cy_id.clone()))
        .await;
    assert_eq!(asked["approval"]["asked_of"]["name"], "Cy", "{asked}");
    let state: Value = ada.invoke_ok("customers_approval", (id,)).await;
    assert_eq!(
        state["approval"]["asked_of"]["away"]["stand_in"]["name"], "Bob",
        "{state}"
    );
    assert_eq!(state["approval"]["asked_of"]["away"]["until"], until);

    // Bob is told, for Cy, and has it in the inbox, for Cy.
    let told = titles(&bob, "approval").await;
    assert!(
        told.iter()
            .any(|t| t.starts_with("For Cy, who is away:")
                && t.contains(&format!("Away{nanos} One"))),
        "{told:?}"
    );
    let inbox: Value = bob.invoke_ok("inbox_index", ()).await;
    let items = waiting(&inbox, id);
    assert_eq!(items.len(), 1, "{inbox}");
    assert_eq!(items[0]["for"], json!({ "id": cy_id, "name": "Cy" }));
    // Cy, away, still has it too, not marked.
    let inbox: Value = cy.invoke_ok("inbox_index", ()).await;
    let items = waiting(&inbox, id);
    assert_eq!(items.len(), 1, "{inbox}");
    assert!(items[0].get("for").is_none(), "{inbox}");

    // Bob may decide, Ada (who asked) may not; Bob approves for Cy.
    let bobs: Value = bob.invoke_ok("customers_approval", (id,)).await;
    assert_eq!(bobs["can"]["approve"], true, "{bobs}");
    let adas: Value = ada.invoke_ok("customers_approval", (id,)).await;
    assert_eq!(adas["can"]["approve"], false);
    let done: Value = bob.invoke_ok("customers_approve", (id,)).await;
    assert_eq!(done["approval"]["state"], "approved", "{done}");
    assert_eq!(
        done["approval"]["decided_by"],
        json!({ "id": bob_id, "name": "Bob" })
    );
    assert_eq!(
        done["approval"]["decided_for"],
        json!({ "id": cy_id, "name": "Cy" })
    );
    // Ada is told who, for whom; the history keeps it.
    let told = titles(&ada, "approval-decided").await;
    assert!(
        told.iter()
            .any(|t| t.starts_with("Bob (for Cy) approved")
                && t.contains(&format!("Away{nanos} One"))),
        "{told:?}"
    );
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (id,)).await;
    let approved = lines.iter().find(|l| l["action"] == "approved").unwrap();
    assert_eq!(approved["user"]["name"], "Bob", "{approved}");
    assert_eq!(approved["changes"]["for"][1], json!(cy_id), "{approved}");
    assert_eq!(approved["names"][&cy_id], "Cy", "{approved}");

    // Cy back: Bob decides nothing of Cy's.
    let backed: Value = cy.invoke_ok("back", ()).await;
    assert!(backed["away"].is_null(), "{backed}");
    let two = customer(&ada, format!("Away{nanos} Two")).await;
    let _: Value = ada
        .invoke_ok("customers_ask_approval", (two, cy_id.clone()))
        .await;
    let bobs: Value = bob.invoke_ok("customers_approval", (two,)).await;
    assert_eq!(bobs["can"]["approve"], false, "{bobs}");
    assert!(bobs["approval"]["asked_of"].get("away").is_none(), "{bobs}");
    let refused = bob.invoke_err("customers_approve", (two,)).await;
    assert!(refused.contains("Only the person asked"), "{refused}");
    let inbox: Value = bob.invoke_ok("inbox_index", ()).await;
    assert!(waiting(&inbox, two).is_empty(), "{inbox}");

    // Someone else's period: Ada may (`elyra.away-for`), Bob may not.
    let refused = bob
        .invoke_err(
            "set_away_for",
            (ada_id.clone(), json!({ "stand_in": cy_id })),
        )
        .await;
    assert!(refused.contains("someone else away"), "{refused}");
    let set: Value = ada
        .invoke_ok(
            "set_away_for",
            (bob_id.clone(), json!({ "stand_in": cy_id })),
        )
        .await;
    assert_eq!(set["away"]["stand_in"]["name"], "Cy", "{set}");
    assert!(set["away"]["until"].is_null(), "until Bob is back: {set}");
    let bobs: Value = bob.invoke_ok("away", ()).await;
    assert_eq!(bobs["away"]["stand_in"]["name"], "Cy", "{bobs}");
    let _: Value = ada.invoke_ok("back_for", (bob_id.clone(),)).await;
    let bobs: Value = bob.invoke_ok("away", ()).await;
    assert!(bobs["away"].is_null(), "{bobs}");
}
