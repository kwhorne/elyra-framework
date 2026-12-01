//! RFC 0099 against a real Laravel app (scripts/laravel-backend.sh): the
//! user's inbox through the package's `Route::elyraInbox()`: a customer
//! waiting for Bob's approval, the ones assigned to him (not a closed one,
//! which the model's `scopeInbox` leaves out, nor one he may not see), his
//! reminder that's due (not the one that isn't), the counts, and each gone
//! once it's done.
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
async fn customers_remind(ctx: Ctx, id: i64, at: i64, note: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/reminders"))
        .body(&json!({ "at": at, "note": note }))
        .json()
        .await?)
}

#[command]
async fn reminders_update(ctx: Ctx, id: i64, change: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .patch(format!("/api/elyra/reminders/{id}"))
        .body(&change)
        .json()
        .await?)
}

/// What `make:inbox --backend` generates.
#[command]
async fn inbox_index(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx.get::<Backend>().get("/api/elyra/inbox").json().await?)
}

#[command]
async fn inbox_counts(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/inbox/counts")
        .json()
        .await?)
}

fn app(url: &str) -> TestApp {
    TestApp::new(App::new().backend(Backend::new(url)).commands(commands![
        customers_store,
        customers_ask_approval,
        customers_approve,
        customers_remind,
        reminders_update,
        inbox_index,
        inbox_counts
    ]))
}

/// This run's titles in a section, without the run's prefix.
fn titles(inbox: &Value, section: &str, run: &str) -> Vec<String> {
    let mut out: Vec<String> = inbox[section]
        .as_array()
        .unwrap_or_else(|| panic!("no {section}: {inbox}"))
        .iter()
        .filter_map(|i| i["title"].as_str())
        .filter_map(|t| t.strip_prefix(&format!("{run} ")))
        .map(str::to_string)
        .collect();
    out.sort();
    out
}

#[tokio::test]
async fn the_inbox_over_laravel() {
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
    let run = format!("Inbox{stamp}");
    let before: Value = bob.invoke_ok("inbox_counts", ()).await;

    let mut ids = std::collections::BTreeMap::new();
    for (name, handler) in [
        ("Asked", None),
        ("Handled", Some(&bob_id)),
        ("Handled (closed)", Some(&bob_id)),
        ("Handled (hidden)", Some(&bob_id)),
        ("Remind", None),
    ] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("{run} {name}"),
                    "email": format!("{}-{stamp}@example.com", name.to_lowercase().replace([' ', '(', ')'], "")),
                    "handler_id": handler,
                }),),
            )
            .await;
        ids.insert(name, made["id"].as_i64().unwrap());
    }
    let _: Value = ada
        .invoke_ok("customers_ask_approval", (ids["Asked"], bob_id.clone()))
        .await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let due: Value = bob
        .invoke_ok(
            "customers_remind",
            (ids["Remind"], now - 60, "Call them".to_string()),
        )
        .await;
    let _: Value = bob
        .invoke_ok(
            "customers_remind",
            (ids["Remind"], now + 86_400, "Later".to_string()),
        )
        .await;

    // Bob's: waiting for his approval, assigned to him (not the closed one,
    // nor the one he may not see), his reminder that's due.
    let inbox: Value = bob.invoke_ok("inbox_index", ()).await;
    assert_eq!(titles(&inbox, "waiting", &run), ["Asked"], "{inbox}");
    assert_eq!(titles(&inbox, "assigned", &run), ["Handled"], "{inbox}");
    assert_eq!(titles(&inbox, "reminders", &run), ["Remind"], "{inbox}");
    let waiting = inbox["waiting"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["record"].as_str() == Some(ids["Asked"].to_string().as_str()))
        .unwrap();
    assert_eq!(waiting["model"], "customers");
    assert_eq!(waiting["kind"], "customer");
    assert_eq!(waiting["url"], format!("/customers/{}", ids["Asked"]));
    assert!(waiting["since"].as_i64().unwrap() >= now - 5, "{waiting}");
    let reminder = inbox["reminders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["record"].as_str() == Some(ids["Remind"].to_string().as_str()))
        .unwrap();
    assert_eq!(reminder["reminder"]["id"], due["id"], "{reminder}");
    assert_eq!(reminder["reminder"]["note"], "Call them");

    // The counts: one more of each, the same from either route.
    let counts: Value = bob.invoke_ok("inbox_counts", ()).await;
    assert_eq!(counts, inbox["counts"]);
    for section in ["waiting", "assigned", "reminders"] {
        assert_eq!(
            counts[section].as_i64().unwrap(),
            before[section].as_i64().unwrap() + 1,
            "{section}: {before} → {counts}"
        );
    }

    // Ada's isn't Bob's: she asked, it doesn't wait for her.
    let hers: Value = ada.invoke_ok("inbox_index", ()).await;
    assert!(titles(&hers, "waiting", &run).is_empty(), "{hers}");
    assert!(titles(&hers, "assigned", &run).is_empty(), "{hers}");

    // Approved and done: gone, and counted no more.
    let _: Value = bob.invoke_ok("customers_approve", (ids["Asked"],)).await;
    let _: Value = bob
        .invoke_ok(
            "reminders_update",
            (due["id"].as_i64().unwrap(), json!({ "done": true })),
        )
        .await;
    let inbox: Value = bob.invoke_ok("inbox_index", ()).await;
    assert!(titles(&inbox, "waiting", &run).is_empty(), "{inbox}");
    assert!(titles(&inbox, "reminders", &run).is_empty(), "{inbox}");
    let counts: Value = bob.invoke_ok("inbox_counts", ()).await;
    assert_eq!(counts["waiting"], before["waiting"]);
    assert_eq!(counts["reminders"], before["reminders"]);
}
