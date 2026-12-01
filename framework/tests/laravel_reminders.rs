//! RFC 0095 against a real Laravel app (scripts/laravel-backend.sh): a
//! user's reminders on a customer, through the package's
//! `Route::elyraReminders()`: theirs only, the record's open ones, told
//! once when due (what `elyra:reminders` does every minute), done, snoozed
//! and told again, deleted; one on a customer that's gone opens the list.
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
async fn customers_destroy(ctx: Ctx, id: i64) -> elyra::Result<()> {
    ctx.get::<Backend>()
        .delete(format!("/api/customers/{id}"))
        .send()
        .await?;
    Ok(())
}

/// What `make:resource --backend --remind` generates.
#[command]
async fn customers_reminders(ctx: Ctx, id: i64) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/reminders"))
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

/// What `make:reminders --backend` generates.
#[command]
async fn reminders_index(ctx: Ctx, done: bool) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/elyra/reminders")
        .query(&json!({ "done": if done { "1" } else { "0" } }))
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

#[command]
async fn reminders_delete(ctx: Ctx, id: i64) -> elyra::Result<()> {
    ctx.get::<Backend>()
        .delete(format!("/api/elyra/reminders/{id}"))
        .send()
        .await?;
    Ok(())
}

/// What the schedule runs every minute.
#[command]
async fn reminders_send(ctx: Ctx) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post("/api/test/reminders/send")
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
        customers_destroy,
        customers_reminders,
        customers_remind,
        reminders_index,
        reminders_update,
        reminders_delete,
        reminders_send,
        notifications_index
    ]))
}

/// The notifications about reminder `id`.
async fn told(app: &TestApp, id: &Value) -> Vec<Value> {
    let list: Value = app.invoke_ok("notifications_index", ()).await;
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| &n["data"]["reminder"] == id)
        .cloned()
        .collect()
}

#[tokio::test]
async fn reminders_on_a_customer_over_laravel() {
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
    bob.get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let (secs, stamp) = (now.as_secs() as i64, now.as_nanos());
    let mut ids = Vec::new();
    for n in 1..=2 {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("Reminded {n} {stamp}"),
                    "email": format!("reminded-{n}-{stamp}@example.com"),
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let id = ids[0];

    // Ada's: one due now, one next week; Bob's isn't hers.
    let due: Value = ada
        .invoke_ok(
            "customers_remind",
            (id, secs - 60, "  Call if not paid  ".to_string()),
        )
        .await;
    assert_eq!(due["note"], "Call if not paid", "{due}");
    assert_eq!(due["title"], format!("Reminded 1 {stamp}"));
    assert_eq!(due["model"], "customers");
    let later: Value = ada
        .invoke_ok("customers_remind", (id, secs + 7 * 86400, String::new()))
        .await;
    let _: Value = bob
        .invoke_ok("customers_remind", (id, secs - 60, "Bob's".to_string()))
        .await;
    let here: Vec<Value> = ada.invoke_ok("customers_reminders", (id,)).await;
    assert_eq!(
        here.iter().map(|r| r["id"].clone()).collect::<Vec<_>>(),
        [due["id"].clone(), later["id"].clone()]
    );

    // Told once when due, linked to the customer.
    let _: Value = ada.invoke_ok("reminders_send", ()).await;
    let _: Value = ada.invoke_ok("reminders_send", ()).await;
    let notices = told(&ada, &due["id"]).await;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(
        notices[0]["data"]["title"],
        format!("Reminder: Reminded 1 {stamp}")
    );
    assert_eq!(notices[0]["data"]["body"], "Call if not paid");
    assert_eq!(notices[0]["data"]["url"], format!("/customers/{id}"));
    // Its kind, for *Done* and *Snooze* in the OS's notice (RFC 0104).
    assert_eq!(notices[0]["data"]["action"], "reminder");
    assert!(told(&ada, &later["id"]).await.is_empty());

    // Bob may not touch Ada's.
    let refused = bob
        .invoke_err(
            "reminders_update",
            (due["id"].as_i64().unwrap(), json!({ "done": true })),
        )
        .await;
    assert!(!refused.is_empty());

    // Snoozed: open again, told again when it's due.
    let snoozed: Value = ada
        .invoke_ok(
            "reminders_update",
            (due["id"].as_i64().unwrap(), json!({ "at": secs - 1 })),
        )
        .await;
    assert_eq!(snoozed["told_at"], Value::Null, "{snoozed}");
    let _: Value = ada.invoke_ok("reminders_send", ()).await;
    assert_eq!(told(&ada, &due["id"]).await.len(), 2);

    // Done: out of the open ones, in with `done`.
    let done: Value = ada
        .invoke_ok(
            "reminders_update",
            (due["id"].as_i64().unwrap(), json!({ "done": true })),
        )
        .await;
    assert!(done["done_at"].is_number(), "{done}");
    let open: Vec<Value> = ada.invoke_ok("reminders_index", (false,)).await;
    assert!(!open.iter().any(|r| r["id"] == due["id"]));
    assert!(open.iter().any(|r| r["id"] == later["id"]));
    let all: Vec<Value> = ada.invoke_ok("reminders_index", (true,)).await;
    assert!(all.iter().any(|r| r["id"] == due["id"]));

    // On a customer that's gone: it opens the reminders instead.
    let gone: Value = ada
        .invoke_ok("customers_remind", (ids[1], secs - 60, String::new()))
        .await;
    let _: () = ada.invoke_ok("customers_destroy", (ids[1],)).await;
    let _: Value = ada.invoke_ok("reminders_send", ()).await;
    let notices = told(&ada, &gone["id"]).await;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0]["data"]["url"], "/reminders");
    assert_eq!(notices[0]["data"]["gone"], true);

    // Deleted.
    let _: () = ada
        .invoke_ok("reminders_delete", (later["id"].as_i64().unwrap(),))
        .await;
    let here: Vec<Value> = ada.invoke_ok("customers_reminders", (id,)).await;
    assert!(here.is_empty(), "{here:?}");
}
