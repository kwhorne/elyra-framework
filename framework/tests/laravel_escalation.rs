//! RFC 0109 against a real Laravel app (scripts/laravel-backend.sh): a
//! customer's `escalateTo()` names Ada when it's a day overdue and Cy when
//! its approval has waited three days. `php artisan elyra:due` tells them
//! once each: a customer Bob has, and one nobody has; not Bob, who has it,
//! and not one overdue by less than a day. Ada's inbox lists them under
//! *Escalated to me* until the date moves; the history keeps a line. An
//! approval Bob hasn't decided in four days (`--now`) is Cy's, until Bob
//! approves it. And stuck (RFC 0111): a customer in *Waiting* six days
//! (its move moved back with `php artisan tinker`) is Ada's, once, while
//! it's still there. Skipped unless `ELYRA_LARAVEL_URL` and `ELYRA_LARAVEL_DIR`
//! say where the app is; CI starts one.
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
async fn customers_update(ctx: Ctx, id: i64, input: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .put(format!("/api/customers/{id}"))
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
async fn customers_ask(ctx: Ctx, id: i64, person: String) -> elyra::Result<Value> {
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
async fn customers_move(ctx: Ctx, id: i64, to: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/stage"))
        .body(&json!({ "to": to }))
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
        customers_history,
        customers_ask,
        customers_approve,
        customers_move,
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

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// The day `days` from today, in UTC (the test app's timezone), as ISO.
fn day(days: i64) -> String {
    // Howard Hinnant's civil_from_days.
    let z = now().div_euclid(86_400) + days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The titles of `app`'s `escalated` notices about `name`.
async fn told(app: &TestApp, name: &str) -> Vec<String> {
    let list: Value = app.invoke_ok("notifications_index", ()).await;
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["data"]["action"] == "escalated")
        .map(|n| n["data"]["title"].as_str().unwrap_or_default().to_string())
        .filter(|t| t.contains(name))
        .collect()
}

/// `app`'s *Escalated to me* items of this run.
async fn escalated(app: &TestApp, run: &str) -> Vec<Value> {
    let inbox: Value = app.invoke_ok("inbox_index", ()).await;
    inbox["escalated"]
        .as_array()
        .unwrap_or_else(|| panic!("no escalated section: {inbox}"))
        .iter()
        .filter(|i| i["title"].as_str().unwrap_or_default().starts_with(run))
        .cloned()
        .collect()
}

fn artisan(dir: &str, args: &[&str]) {
    let out = std::process::Command::new("php")
        .arg("artisan")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("php");
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[tokio::test]
async fn escalation_over_laravel() {
    let (Ok(url), Ok(dir)) = (
        std::env::var("ELYRA_LARAVEL_URL"),
        std::env::var("ELYRA_LARAVEL_DIR"),
    ) else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL and ELYRA_LARAVEL_DIR (see scripts/laravel-backend.sh)");
        return;
    };
    let (ada, _) = sign_in(&url, "ada@example.com").await;
    let (bob, bob_id) = sign_in(&url, "bob@example.com").await;
    let (cy, _) = sign_in(&url, "cy@example.com").await;
    let run = format!("Esc{}", now());

    // Bob's, two days late; nobody's, two days late; Bob's, late since
    // midnight (less than the day it may be); Bob's, to be approved.
    let mut ids = std::collections::BTreeMap::new();
    for (name, handler, due) in [
        ("Late", Some(&bob_id), Some(day(-3))),
        ("Nobody", None, Some(day(-3))),
        ("Fresh", Some(&bob_id), Some(day(-1))),
        ("Ask", Some(&bob_id), None),
    ] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("{run} {name}"),
                    "email": format!("{}-{}@example.com", run.to_lowercase(), name.to_lowercase()),
                    "handler_id": handler,
                    "due_on": due,
                }),),
            )
            .await;
        ids.insert(name, made["id"].as_i64().unwrap());
    }

    artisan(&dir, &["elyra:due"]);
    assert_eq!(
        told(&ada, &format!("{run} Late")).await,
        [format!("Customer {run} Late is 2 days overdue: Bob has it")]
    );
    assert_eq!(
        told(&ada, &format!("{run} Nobody")).await,
        [format!(
            "Customer {run} Nobody is 2 days overdue: nobody has it"
        )]
    );
    assert!(told(&ada, &format!("{run} Fresh")).await.is_empty());
    // Not who has it.
    assert!(told(&bob, &run).await.is_empty());
    // Once.
    artisan(&dir, &["elyra:due"]);
    assert_eq!(told(&ada, &format!("{run} Late")).await.len(), 1);

    // Ada's inbox: the longest late first, each with who has it.
    let items = escalated(&ada, &run).await;
    let names: Vec<&str> = items
        .iter()
        .map(|i| i["title"].as_str().unwrap().rsplit(' ').next().unwrap())
        .collect();
    assert_eq!(names, ["Late", "Nobody"], "{items:?}");
    assert_eq!(items[0]["why"], "due");
    assert_eq!(items[0]["holder"]["name"], "Bob", "{}", items[0]);
    assert_eq!(items[0]["holder"]["team"], false);
    assert_eq!(items[0]["overdue"], true);
    assert!(items[1]["holder"].is_null(), "{}", items[1]);
    assert!(escalated(&bob, &run).await.is_empty());

    // The history: told by the app.
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (ids["Late"],)).await;
    let line = lines
        .iter()
        .find(|l| l["action"] == "escalated")
        .unwrap_or_else(|| panic!("no escalated line: {lines:?}"));
    assert_eq!(line["changes"]["why"][1], "due", "{line}");
    assert!(line["user"].is_null(), "{line}");
    assert!(
        line["names"]
            .as_object()
            .unwrap()
            .values()
            .any(|n| n == "Ada"),
        "{line}"
    );

    // A new date: no longer late, out of the inbox.
    let _: Value = ada
        .invoke_ok(
            "customers_update",
            (ids["Late"], json!({ "due_on": day(5) })),
        )
        .await;
    let names: Vec<String> = escalated(&ada, &run)
        .await
        .iter()
        .map(|i| i["title"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, [format!("{run} Nobody")]);

    // An approval Bob hasn't decided: Cy's, four days on.
    let _: Value = ada
        .invoke_ok("customers_ask", (ids["Ask"], bob_id.clone()))
        .await;
    artisan(&dir, &["elyra:due"]);
    assert!(told(&cy, &format!("{run} Ask")).await.is_empty());
    let later = (now() + 4 * 86_400).to_string();
    artisan(&dir, &["elyra:due", &format!("--now={later}")]);
    assert_eq!(
        told(&cy, &format!("{run} Ask")).await,
        [format!(
            "Customer {run} Ask has waited 4 days for Bob's approval"
        )]
    );
    let items = escalated(&cy, &run).await;
    let ask = items
        .iter()
        .find(|i| i["why"] == "approval")
        .unwrap_or_else(|| panic!("no approval: {items:?}"));
    assert_eq!(ask["holder"]["name"], "Bob");
    // Approved: out of Cy's inbox.
    let _: Value = bob.invoke_ok("customers_approve", (ids["Ask"],)).await;
    assert!(escalated(&cy, &run)
        .await
        .iter()
        .all(|i| i["why"] != "approval"));

    // Stuck (RFC 0111): six days in *Waiting*, which escalates at five.
    let made: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": format!("{run} Stuck"),
                "email": format!("{}-stuck@example.com", run.to_lowercase()),
                "handler_id": bob_id,
            }),),
        )
        .await;
    let stuck = made["id"].as_i64().unwrap();
    for to in ["open", "waiting"] {
        let _: Value = ada
            .invoke_ok("customers_move", (stuck, to.to_string()))
            .await;
    }
    artisan(&dir, &["elyra:due"]);
    assert!(told(&ada, &format!("{run} Stuck")).await.is_empty());
    artisan(
        &dir,
        &[
            "tinker",
            &format!("--execute=DB::table('elyra_stage_moves')->where('model', 'customers')->where('record', '{stuck}')->decrement('at', 518400);"),
        ],
    );
    artisan(&dir, &["elyra:due"]);
    assert_eq!(
        told(&ada, &format!("{run} Stuck")).await,
        [format!(
            "Customer {run} Stuck has been in Waiting for 6 days: Bob has it"
        )]
    );
    // Not who has it; once.
    assert!(told(&bob, &format!("{run} Stuck")).await.is_empty());
    artisan(&dir, &["elyra:due"]);
    assert_eq!(told(&ada, &format!("{run} Stuck")).await.len(), 1);
    let items = escalated(&ada, &format!("{run} Stuck")).await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["why"], "stale");
    assert_eq!(items[0]["stage"]["label"], "Waiting", "{}", items[0]);
    assert_eq!(items[0]["holder"]["name"], "Bob");
    assert!(
        now() - items[0]["late"].as_i64().unwrap() >= 518_400,
        "{}",
        items[0]
    );
    let lines: Vec<Value> = ada.invoke_ok("customers_history", (stuck,)).await;
    let line = lines
        .iter()
        .find(|l| l["action"] == "escalated")
        .unwrap_or_else(|| panic!("no escalated line: {lines:?}"));
    assert_eq!(line["changes"]["why"][1], "stale", "{line}");
    assert_eq!(line["changes"]["stage"][1], "Waiting", "{line}");
    // Moved on: out of the inbox.
    let _: Value = ada
        .invoke_ok("customers_move", (stuck, "open".to_string()))
        .await;
    assert!(escalated(&ada, &format!("{run} Stuck")).await.is_empty());
}
