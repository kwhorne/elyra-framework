//! RFC 0102 against a real Laravel app (scripts/laravel-backend.sh): the
//! package's teams (Support: Bob and Cy; Finance: Cy), a customer in
//! Support's queue in their inboxes and not in Ada's, taken by Bob (not by
//! Ada, who isn't in it, nor by Cy after him), the history naming the team,
//! and a team's approval step decided by one of it.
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

/// What `make:resource --backend` generates for a `:team` field.
#[command]
async fn customers_teams(ctx: Ctx, search: String) -> elyra::Result<Vec<Value>> {
    #[derive(serde::Serialize)]
    struct Search {
        search: String,
    }
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/teams")
        .query(&Search { search })
        .json()
        .await?)
}

#[command]
async fn teams_mine(ctx: Ctx) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/teams?mine=1")
        .json()
        .await?)
}

#[command]
async fn customers_take(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/take"))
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

#[command]
async fn inbox_index(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx.get::<Backend>().get("/api/elyra/inbox").json().await?)
}

fn app(url: &str) -> TestApp {
    TestApp::new(App::new().backend(Backend::new(url)).commands(commands![
        customers_store,
        customers_history,
        customers_teams,
        teams_mine,
        customers_take,
        customers_approval,
        customers_ask_approval,
        customers_approve,
        inbox_index
    ]))
}

async fn sign_in(url: &str, email: &str) -> (TestApp, String) {
    let app = app(url);
    let user = app.get::<Auth>().sign_in(email, "secret").await.unwrap();
    (app, user["id"].to_string())
}

/// The records of customer `id` in an inbox's `section`.
fn in_section(inbox: &Value, section: &str, id: i64) -> Vec<Value> {
    let id = id.to_string();
    inbox[section]
        .as_array()
        .unwrap_or_else(|| panic!("no {section}: {inbox}"))
        .iter()
        .filter(|i| i["record"].as_str() == Some(id.as_str()))
        .cloned()
        .collect()
}

#[tokio::test]
async fn teams_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let (ada, _) = sign_in(&url, "ada@example.com").await;
    let (bob, bob_id) = sign_in(&url, "bob@example.com").await;
    let (cy, cy_id) = sign_in(&url, "cy@example.com").await;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    // The teams: found by name; each user's own.
    let found: Vec<Value> = ada
        .invoke_ok("customers_teams", ("Supp".to_string(),))
        .await;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["name"], "Support");
    let support = found[0]["id"].as_str().unwrap().to_string();
    let bobs: Vec<Value> = bob.invoke_ok("teams_mine", ()).await;
    assert_eq!(bobs, vec![json!({ "id": support, "name": "Support" })]);
    let adas: Vec<Value> = ada.invoke_ok("teams_mine", ()).await;
    assert!(adas.is_empty(), "{adas:?}");

    // A customer in Support's queue: in Bob's and Cy's inboxes, not Ada's.
    let made: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": format!("Teams{stamp} Queued"),
                "email": format!("teams-queued-{stamp}@example.com"),
                "queue_id": support,
            }),),
        )
        .await;
    let id = made["id"].as_i64().unwrap();
    for who in [&bob, &cy] {
        let inbox: Value = who.invoke_ok("inbox_index", ()).await;
        let items = in_section(&inbox, "team", id);
        assert_eq!(items.len(), 1, "{inbox}");
        assert_eq!(items[0]["team"]["name"], "Support");
    }
    let inbox: Value = ada.invoke_ok("inbox_index", ()).await;
    assert!(in_section(&inbox, "team", id).is_empty());

    // The history names the team.
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (id,)).await;
    let created = lines.iter().find(|l| l["action"] == "created").unwrap();
    assert_eq!(created["names"][&support], "Support", "{created}");

    // Ada isn't in Support: she may not take it. Bob takes it; Cy, after, may not.
    let refused = ada.invoke_err("customers_take", (id,)).await;
    assert!(refused.contains("team"), "{refused}");
    let taken: Value = bob.invoke_ok("customers_take", (id,)).await;
    assert_eq!(
        taken["handler_id"].as_str(),
        Some(bob_id.as_str()),
        "{taken}"
    );
    let late = cy.invoke_err("customers_take", (id,)).await;
    assert!(late.contains("took it"), "{late}");
    // Now Bob's, not the team's.
    let inbox: Value = bob.invoke_ok("inbox_index", ()).await;
    assert!(in_section(&inbox, "team", id).is_empty(), "{inbox}");
    assert_eq!(in_section(&inbox, "assigned", id).len(), 1, "{inbox}");
    let inbox: Value = cy.invoke_ok("inbox_index", ()).await;
    assert!(in_section(&inbox, "team", id).is_empty(), "{inbox}");

    // Over 100 000: Finance approves after Bob, any one of it (Cy).
    let big: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": format!("Teams{stamp} Big"),
                "email": format!("teams-big-{stamp}@example.com"),
                "credit": 200_000,
            }),),
        )
        .await;
    let big = big["id"].as_i64().unwrap();
    let asked: Value = ada
        .invoke_ok("customers_ask_approval", (big, bob_id.clone()))
        .await;
    assert_eq!(asked["approval"]["people"][1]["name"], "Finance", "{asked}");
    let _: Value = bob.invoke_ok("customers_approve", (big,)).await;
    let now: Value = cy.invoke_ok("customers_approval", (big,)).await;
    assert_eq!(now["approval"]["asked_of"]["name"], "Finance", "{now}");
    assert_eq!(now["can"]["approve"], true, "{now}");
    // Bob isn't in Finance; Ada asked.
    let bobs: Value = bob.invoke_ok("customers_approval", (big,)).await;
    assert_eq!(bobs["can"]["approve"], false);
    // In Cy's inbox, waiting for her team.
    let inbox: Value = cy.invoke_ok("inbox_index", ()).await;
    assert_eq!(in_section(&inbox, "waiting", big).len(), 1, "{inbox}");
    let done: Value = cy.invoke_ok("customers_approve", (big,)).await;
    assert_eq!(done["approval"]["state"], "approved", "{done}");
    assert_eq!(
        done["approval"]["decided_by"],
        json!({ "id": cy_id, "name": "Cy" })
    );
    assert_eq!(done["approval"]["done"][0]["name"], "Bob");
}
