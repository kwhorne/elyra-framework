//! RFC 0097 against a real Laravel app (scripts/laravel-backend.sh): a
//! customer sent to someone to approve, through the package's
//! `Route::elyraApprovals()`: asked of Bob, who is told; approved by him
//! and not by the one who asked; asked again when its credit changes;
//! declined with a reason; withdrawn; each step a history line. And the
//! list by its approvals (RFC 0098): *Waiting for me*, each state, and
//! each row's beside the page. And many at once (RFC 0100): the ones
//! waiting for the user decided, the rest skipped and said, the one who
//! asked told once for many. And in steps (RFC 0101): the people asked
//! in order and the model's rule after, the next asked when one approves,
//! a decline ending it, a change starting it again.
//! Skipped unless `ELYRA_LARAVEL_URL` says where the app is; CI starts one.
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
async fn customers_index(ctx: Ctx, query: Value) -> elyra::Result<Page<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/customers")
        .query(&query)
        .json()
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

/// What `make:resource --backend --approval` generates.
#[command]
async fn customers_approval(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/approval"))
        .json()
        .await?)
}

#[command]
async fn customers_ask_approval(
    ctx: Ctx,
    id: i64,
    person: String,
    note: String,
) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/approval"))
        .body(&json!({ "person": person, "note": note }))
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
async fn customers_decline(ctx: Ctx, id: i64, reason: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/approval/decline"))
        .body(&json!({ "reason": reason }))
        .json()
        .await?)
}

/// Asking several, in order (RFC 0101).
#[command]
async fn customers_ask_people(ctx: Ctx, id: i64, people: Vec<String>) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/approval"))
        .body(&json!({ "people": people, "note": "" }))
        .json()
        .await?)
}

/// What `make:resource --backend --approval` generates for many (RFC 0100).
#[command]
async fn customers_approve_many(ctx: Ctx, ids: Vec<i64>) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post("/api/customers/approvals/approve")
        .body(&json!({ "ids": ids }))
        .json()
        .await?)
}

#[command]
async fn customers_decline_many(ctx: Ctx, ids: Vec<i64>, reason: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post("/api/customers/approvals/decline")
        .body(&json!({ "ids": ids, "reason": reason }))
        .json()
        .await?)
}

#[command]
async fn customers_withdraw_approval(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .delete(format!("/api/customers/{id}/approval"))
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
        customers_index,
        customers_update_many,
        customers_history,
        customers_approval,
        customers_ask_approval,
        customers_approve,
        customers_decline,
        customers_withdraw_approval,
        customers_approve_many,
        customers_decline_many,
        customers_ask_people,
        notifications_index
    ]))
}

/// Customer `id`'s approval and what the user may do with it.
async fn approval_of(app: &TestApp, id: i64) -> Value {
    app.invoke_ok("customers_approval", (id,)).await
}

/// This run's customers whose approval is any of `states` (RFC 0098).
async fn by_approval(app: &TestApp, search: &str, states: Value) -> Page<Value> {
    let query = json!({ "search": search, "filters": { "approval": states } });
    app.invoke_ok("customers_index", (query,)).await
}

/// The notices about customer `id`.
async fn told(app: &TestApp, id: i64) -> Vec<Value> {
    let list: Value = app.invoke_ok("notifications_index", ()).await;
    let record = id.to_string();
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| {
            n["data"]["record"].as_str() == Some(record.as_str())
                && n["data"]["action"]
                    .as_str()
                    .is_some_and(|a| a.starts_with("approval"))
        })
        .cloned()
        .collect()
}

#[tokio::test]
async fn approving_a_customer_over_laravel() {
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
    let made: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": format!("Approved {stamp}"),
                "email": format!("approved-{stamp}@example.com"),
            }),),
        )
        .await;
    let id = made["id"].as_i64().unwrap();

    // Not asked: Ada may ask (she may update it); Bob may not.
    let state: Value = ada.invoke_ok("customers_approval", (id,)).await;
    assert_eq!(state["approval"], Value::Null);
    assert_eq!(state["can"]["ask"], true);
    let state: Value = bob.invoke_ok("customers_approval", (id,)).await;
    assert_eq!(state["can"]["ask"], false);

    // Nobody asks themselves.
    let refused = ada
        .invoke_err(
            "customers_ask_approval",
            (id, ada_id.clone(), String::new()),
        )
        .await;
    assert!(refused.contains("someone else"), "{refused}");

    // Ada asks Bob: he's told, and may approve; she may withdraw, not approve.
    let state: Value = ada
        .invoke_ok(
            "customers_ask_approval",
            (
                id,
                bob_id.clone(),
                "Credit for the new contract".to_string(),
            ),
        )
        .await;
    assert_eq!(state["approval"]["state"], "waiting", "{state}");
    assert_eq!(
        state["approval"]["asked_of"],
        json!({ "id": bob_id, "name": "Bob" })
    );
    assert_eq!(state["can"]["withdraw"], true);
    assert_eq!(state["can"]["approve"], false);
    let notices = told(&bob, id).await;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(
        notices[0]["data"]["title"],
        format!("Ada asks you to approve customer Approved {stamp}")
    );
    assert!(!ada.invoke_err("customers_approve", (id,)).await.is_empty());
    let state: Value = bob.invoke_ok("customers_approval", (id,)).await;
    assert_eq!(state["can"]["approve"], true);

    // Bob approves: Ada is told.
    let state: Value = bob.invoke_ok("customers_approve", (id,)).await;
    assert_eq!(state["approval"]["state"], "approved", "{state}");
    let to_ada = told(&ada, id).await;
    assert_eq!(to_ada.len(), 1, "{to_ada:?}");
    assert_eq!(
        to_ada[0]["data"]["title"],
        format!("Bob approved customer Approved {stamp}")
    );

    // Its credit changes: waiting again, Bob asked again.
    let _: Value = ada
        .invoke_ok(
            "customers_update_many",
            (vec![id], json!({ "credit": 500 })),
        )
        .await;
    let state: Value = ada.invoke_ok("customers_approval", (id,)).await;
    assert_eq!(state["approval"]["state"], "waiting", "{state}");
    let notices = told(&bob, id).await;
    assert_eq!(notices.len(), 2, "{notices:?}");
    assert!(notices.iter().any(|n| n["data"]["title"]
        == format!("Customer Approved {stamp} was changed after you approved it")));

    // Bob declines, with a reason; a decline without one is refused.
    let refused = bob
        .invoke_err("customers_decline", (id, "  ".to_string()))
        .await;
    assert!(refused.contains("reason"), "{refused}");
    let state: Value = bob
        .invoke_ok("customers_decline", (id, "Too much credit.".to_string()))
        .await;
    assert_eq!(state["approval"]["state"], "declined");
    assert_eq!(state["approval"]["reason"], "Too much credit.");

    // Asked again, and withdrawn.
    let _: Value = ada
        .invoke_ok(
            "customers_ask_approval",
            (id, bob_id.clone(), String::new()),
        )
        .await;
    let state: Value = ada.invoke_ok("customers_withdraw_approval", (id,)).await;
    assert_eq!(state["approval"]["state"], "withdrawn", "{state}");

    // Each step a line in the history.
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (id,)).await;
    let actions: Vec<&str> = lines.iter().filter_map(|l| l["action"].as_str()).collect();
    for step in ["asked", "approved", "reopened", "declined", "withdrawn"] {
        assert!(actions.contains(&step), "{step}: {actions:?}");
    }
    let asked = lines.iter().find(|l| l["action"] == "asked").unwrap();
    assert_eq!(asked["names"][&bob_id], "Bob", "{asked}");
}

#[tokio::test]
async fn the_list_by_its_approvals_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let ada = app(&url);
    ada.get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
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
    // A unique run, every list below narrowed to it by the search.
    let run = format!("Waiting{stamp}");
    let mut ids = std::collections::BTreeMap::new();
    for name in ["Asked", "Approved", "Declined", "Withdrawn", "Never"] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("{run} {name}"),
                    "email": format!("{}-{stamp}@example.com", name.to_lowercase()),
                }),),
            )
            .await;
        ids.insert(name, made["id"].as_i64().unwrap());
    }
    for name in ["Asked", "Approved", "Declined", "Withdrawn"] {
        let _: Value = ada
            .invoke_ok(
                "customers_ask_approval",
                (ids[name], bob_id.clone(), String::new()),
            )
            .await;
    }
    let _: Value = bob.invoke_ok("customers_approve", (ids["Approved"],)).await;
    let _: Value = bob
        .invoke_ok("customers_decline", (ids["Declined"], "No.".to_string()))
        .await;
    let _: Value = ada
        .invoke_ok("customers_withdraw_approval", (ids["Withdrawn"],))
        .await;

    let search = run.to_lowercase();
    let names = |page: &Page<Value>| {
        let mut names: Vec<String> = page
            .data
            .iter()
            .map(|c| {
                c["name"]
                    .as_str()
                    .unwrap()
                    .trim_start_matches(&format!("{run} "))
                    .to_string()
            })
            .collect();
        names.sort();
        names
    };

    // Waiting for me: Bob's, not Ada's, who asked.
    assert_eq!(
        names(&by_approval(&bob, &search, json!(["mine"])).await),
        ["Asked"]
    );
    assert!(names(&by_approval(&ada, &search, json!(["mine"])).await).is_empty());
    // Each state, and any of several.
    assert_eq!(
        names(&by_approval(&ada, &search, json!(["waiting"])).await),
        ["Asked"]
    );
    assert_eq!(
        names(&by_approval(&ada, &search, json!(["approved"])).await),
        ["Approved"]
    );
    assert_eq!(
        names(&by_approval(&ada, &search, json!(["declined", "approved"])).await),
        ["Approved", "Declined"]
    );
    // Never asked, or withdrawn.
    assert_eq!(
        names(&by_approval(&ada, &search, json!(["none"])).await),
        ["Never", "Withdrawn"]
    );
    // An unknown state narrows nothing, as an unknown filter's value.
    assert_eq!(
        names(&by_approval(&ada, &search, json!(["lost"])).await).len(),
        5
    );

    // Each row's approval beside the page, by its key; none for the
    // never asked and the withdrawn.
    let page = by_approval(&ada, &search, json!([])).await;
    assert_eq!(page.data.len(), 5);
    let approvals = page.approvals.expect("approvals beside the page");
    let of = |name: &str| approvals.get(&ids[name].to_string());
    assert_eq!(of("Asked").unwrap().state, "waiting");
    assert_eq!(of("Asked").unwrap().asked_of, bob_id);
    assert_eq!(of("Asked").unwrap().asked_of_name.as_deref(), Some("Bob"));
    assert_eq!(of("Approved").unwrap().state, "approved");
    assert_eq!(of("Declined").unwrap().state, "declined");
    assert!(of("Withdrawn").is_none());
    assert!(of("Never").is_none());

    // Approved, then changed: waiting for Bob again.
    let _: Value = ada
        .invoke_ok(
            "customers_update_many",
            (vec![ids["Approved"]], json!({ "credit": 900 })),
        )
        .await;
    assert_eq!(
        names(&by_approval(&bob, &search, json!(["mine"])).await),
        ["Approved", "Asked"]
    );
}

#[tokio::test]
async fn approving_many_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let ada = app(&url);
    ada.get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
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
    let mut ids = std::collections::BTreeMap::new();
    for name in ["A", "B", "C", "Never"] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("Many{stamp} {name}"),
                    "email": format!("many-{}-{stamp}@example.com", name.to_lowercase()),
                }),),
            )
            .await;
        ids.insert(name, made["id"].as_i64().unwrap());
    }
    for name in ["A", "B", "C"] {
        let _: Value = ada
            .invoke_ok(
                "customers_ask_approval",
                (ids[name], bob_id.clone(), String::new()),
            )
            .await;
    }
    // Bob approves three and one that's gone: two decided, the rest said.
    let answer: Value = bob
        .invoke_ok(
            "customers_approve_many",
            (vec![ids["A"], ids["B"], ids["Never"], 999_999_999],),
        )
        .await;
    assert_eq!(
        answer["decided"],
        json!([ids["A"].to_string(), ids["B"].to_string()]),
        "{answer}"
    );
    let why = |id: i64| {
        answer["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"].as_str() == Some(id.to_string().as_str()))
            .map(|s| s["why"].as_str().unwrap().to_string())
    };
    assert_eq!(
        why(ids["Never"]).as_deref(),
        Some("not-waiting"),
        "{answer}"
    );
    assert_eq!(why(999_999_999).as_deref(), Some("missing"), "{answer}");
    for name in ["A", "B"] {
        let state: Value = ada.invoke_ok("customers_approval", (ids[name],)).await;
        assert_eq!(state["approval"]["state"], "approved", "{name}: {state}");
        let lines: Vec<Value> = ada.invoke_ok("customers_history", (ids[name],)).await;
        assert!(lines.iter().any(|l| l["action"] == "approved"), "{name}");
    }

    // Ada, who asked, is told once for the two.
    let list: Value = ada.invoke_ok("notifications_index", ()).await;
    let a = ids["A"].to_string();
    let about_a: Vec<&Value> = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| {
            n["data"]["records"]
                .as_array()
                .is_some_and(|r| r.iter().any(|x| x.as_str() == Some(a.as_str())))
        })
        .collect();
    assert_eq!(about_a.len(), 1, "{about_a:?}");
    assert_eq!(about_a[0]["data"]["title"], "Bob approved 2 customers");
    assert_eq!(about_a[0]["data"]["url"], "/customers");

    // Ada, who asked, may not decide what waits for Bob.
    let answer: Value = ada
        .invoke_ok("customers_approve_many", (vec![ids["C"]],))
        .await;
    assert_eq!(answer["decided"], json!([]), "{answer}");
    assert_eq!(answer["skipped"][0]["why"], "not-asked", "{answer}");

    // Declining many needs a reason; with one, each declined.
    let refused = bob
        .invoke_err("customers_decline_many", (vec![ids["C"]], " ".to_string()))
        .await;
    assert!(refused.contains("reason"), "{refused}");
    let answer: Value = bob
        .invoke_ok(
            "customers_decline_many",
            (vec![ids["C"]], "A duplicate.".to_string()),
        )
        .await;
    assert_eq!(answer["decided"], json!([ids["C"].to_string()]), "{answer}");
    let state: Value = bob.invoke_ok("customers_approval", (ids["C"],)).await;
    assert_eq!(state["approval"]["reason"], "A duplicate.");
    // One of hers: told of it by its title.
    let told_c = told(&ada, ids["C"]).await;
    assert!(
        told_c
            .iter()
            .any(|n| n["data"]["title"] == format!("Bob declined customer Many{stamp} C")),
        "{told_c:?}"
    );
}

#[tokio::test]
async fn an_approval_in_steps_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let sign_in = |email: &'static str| {
        let url = url.clone();
        async move {
            let app = app(&url);
            let user = app.get::<Auth>().sign_in(email, "secret").await.unwrap();
            (app, user["id"].to_string())
        }
    };
    let (ada, ada_id) = sign_in("ada@example.com").await;
    let (bob, bob_id) = sign_in("bob@example.com").await;
    let (cy, cy_id) = sign_in("cy@example.com").await;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let store = |name: &str, credit: i64| {
        let input = json!({
            "name": format!("Steps{stamp} {name}"),
            "email": format!("steps-{}-{stamp}@example.com", name.to_lowercase()),
            "credit": credit,
        });
        let ada = &ada;
        async move {
            let made: Value = ada.invoke_ok("customers_store", (input,)).await;
            made["id"].as_i64().unwrap()
        }
    };

    // Over 10 000 of credit: Bob, whom Ada asks, then Cy, by the model's rule.
    let big = store("Big", 20_000).await;
    let asked: Value = ada
        .invoke_ok(
            "customers_ask_approval",
            (big, bob_id.clone(), String::new()),
        )
        .await;
    let approval = &asked["approval"];
    assert_eq!(
        (approval["step"].as_i64(), approval["steps"].as_i64()),
        (Some(1), Some(2)),
        "{asked}"
    );
    assert_eq!(
        approval["people"],
        json!([{ "id": bob_id, "name": "Bob" }, { "id": cy_id, "name": "Cy" }])
    );
    // Cy isn't asked yet: nothing for her to approve.
    assert_eq!(approval_of(&cy, big).await["can"]["approve"], false);

    // Bob approves step 1: waiting for Cy, Bob's step done, Ada told.
    let after: Value = bob.invoke_ok("customers_approve", (big,)).await;
    let approval = &after["approval"];
    assert_eq!(approval["state"], "waiting", "{after}");
    assert_eq!(approval["step"], 2);
    assert_eq!(approval["asked_of"]["name"], "Cy");
    assert_eq!(approval["done"][0]["name"], "Bob", "{after}");
    let to_ada = told(&ada, big).await;
    assert!(
        to_ada.iter().any(|n| n["data"]["title"]
            == format!("Bob approved customer Steps{stamp} Big, now waiting for Cy")),
        "{to_ada:?}"
    );
    assert_eq!(told(&cy, big).await.len(), 1);
    assert_eq!(approval_of(&cy, big).await["can"]["approve"], true);
    // The list's *Waiting for me*: Cy's now, not Bob's.
    let search = format!("steps{stamp}");
    assert_eq!(
        by_approval(&cy, &search, json!(["mine"])).await.data.len(),
        1
    );
    assert_eq!(
        by_approval(&bob, &search, json!(["mine"])).await.data.len(),
        0
    );

    // Cy approves the last: approved.
    let after: Value = cy.invoke_ok("customers_approve", (big,)).await;
    assert_eq!(after["approval"]["state"], "approved", "{after}");
    assert_eq!(after["approval"]["done"][0]["name"], "Bob");

    // A change after the yes: from step 1, Bob again.
    let _: Value = ada
        .invoke_ok(
            "customers_update_many",
            (vec![big], json!({ "credit": 30_000 })),
        )
        .await;
    let now = approval_of(&ada, big).await;
    assert_eq!(
        (
            now["approval"]["state"].as_str(),
            now["approval"]["step"].as_i64()
        ),
        (Some("waiting"), Some(1)),
        "{now}"
    );
    assert_eq!(now["approval"]["asked_of"]["name"], "Bob");

    // Part way (Bob's yes, Cy's waiting), a change starts it again too.
    let _: Value = bob.invoke_ok("customers_approve", (big,)).await;
    assert_eq!(approval_of(&ada, big).await["approval"]["step"], 2);
    let _: Value = ada
        .invoke_ok(
            "customers_update_many",
            (vec![big], json!({ "credit": 40_000 })),
        )
        .await;
    let now = approval_of(&ada, big).await;
    assert_eq!(
        (
            now["approval"]["step"].as_i64(),
            now["approval"]["asked_of"]["name"].as_str()
        ),
        (Some(1), Some("Bob")),
        "{now}"
    );
    assert_eq!(now["approval"]["done"], json!([]));

    // A decline at step 2 ends it.
    let _: Value = bob.invoke_ok("customers_approve", (big,)).await;
    let after: Value = cy
        .invoke_ok("customers_decline", (big, "Too much.".to_string()))
        .await;
    assert_eq!(after["approval"]["state"], "declined", "{after}");
    assert_eq!(after["approval"]["step"], 2);
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (big,)).await;
    assert!(
        lines
            .iter()
            .any(|l| l["action"] == "approved" && l["changes"]["step"][1] == "1/2"),
        "{lines:?}"
    );

    // The people picked, in order; under the limit, no rule's step.
    let small = store("Small", 100).await;
    let asked: Value = ada
        .invoke_ok(
            "customers_ask_people",
            (small, vec![cy_id.clone(), bob_id.clone()]),
        )
        .await;
    assert_eq!(
        asked["approval"]["people"],
        json!([{ "id": cy_id, "name": "Cy" }, { "id": bob_id, "name": "Bob" }]),
        "{asked}"
    );
    assert_eq!(asked["approval"]["asked_of"]["name"], "Cy");
    // Nobody asks themselves, not among others either.
    let refused = ada
        .invoke_err(
            "customers_ask_people",
            (small, vec![bob_id.clone(), ada_id.clone()]),
        )
        .await;
    assert!(refused.contains("someone else"), "{refused}");
}
