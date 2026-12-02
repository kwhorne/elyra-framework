//! RFC 0106 against a real Laravel app (scripts/laravel-backend.sh): a
//! customer's `due_on`, Bob's. The list's `due` filter (overdue, today,
//! within a week, no date); Bob's inbox with each `due`, what's due first,
//! soonest first, and how many are overdue; and, with `ELYRA_LARAVEL_DIR`
//! (where the app is, to run `php artisan elyra:due`), Bob told what's due
//! tomorrow and what's overdue, once each, and told again for a moved date.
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

/// The day `days` from today, in UTC (the test app's timezone), as ISO.
fn day(days: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    // Howard Hinnant's civil_from_days.
    let z = now.div_euclid(86_400) + days + 719_468;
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

/// This run's customers whose due date is any of `states`, by name.
async fn by_due(app: &TestApp, search: &str, states: Value) -> Vec<String> {
    let page: Page<Value> = app
        .invoke_ok(
            "customers_index",
            (json!({ "search": search, "filters": { "due_on": states }, "sort": "name" }),),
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

/// The titles of `app`'s `due` notices about `name`.
async fn told(app: &TestApp, name: &str) -> Vec<String> {
    let list: Value = app.invoke_ok("notifications_index", ()).await;
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["data"]["action"] == "due")
        .map(|n| n["data"]["title"].as_str().unwrap_or_default().to_string())
        .filter(|t| t.contains(name))
        .collect()
}

fn artisan(dir: &str, command: &str) {
    let out = std::process::Command::new("php")
        .args(["artisan", command])
        .current_dir(dir)
        .output()
        .expect("php");
    assert!(
        out.status.success(),
        "{command}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[tokio::test]
async fn due_over_laravel() {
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
    let run = format!("Due{stamp}");

    // Bob's customers: overdue, due today, tomorrow, in ten days, and none.
    let mut ids = std::collections::BTreeMap::new();
    for (name, due) in [
        ("Late", Some(day(-2))),
        ("Today", Some(day(0))),
        ("Tomorrow", Some(day(1))),
        ("Later", Some(day(10))),
        ("Never", None),
    ] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("{run} {name}"),
                    "email": format!("{}-{}@example.com", run.to_lowercase(), name.to_lowercase()),
                    "handler_id": bob_id,
                    "due_on": due,
                }),),
            )
            .await;
        ids.insert(name, made["id"].as_i64().unwrap());
    }

    // The list's `due` filter.
    assert_eq!(by_due(&ada, &run, json!(["overdue"])).await, ["Late"]);
    assert_eq!(by_due(&ada, &run, json!(["today"])).await, ["Today"]);
    assert_eq!(
        by_due(&ada, &run, json!(["week"])).await,
        ["Today", "Tomorrow"]
    );
    assert_eq!(by_due(&ada, &run, json!(["none"])).await, ["Never"]);
    assert_eq!(
        by_due(&ada, &run, json!(["overdue", "none"])).await,
        ["Late", "Never"]
    );
    // An unknown state narrows nothing.
    assert_eq!(by_due(&ada, &run, json!(["soon"])).await.len(), 5);

    // Bob's inbox: what's due first, soonest first, then the rest.
    let inbox: Value = bob.invoke_ok("inbox_index", ()).await;
    let mine: Vec<&Value> = inbox["assigned"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["title"].as_str().unwrap_or_default().starts_with(&run))
        .collect();
    let order: Vec<&str> = mine
        .iter()
        .map(|i| i["title"].as_str().unwrap().rsplit(' ').next().unwrap())
        .collect();
    assert_eq!(
        order,
        ["Late", "Today", "Tomorrow", "Later", "Never"],
        "{inbox}"
    );
    assert_eq!(mine[0]["overdue"], true);
    assert_eq!(mine[1]["overdue"], false);
    assert!(mine[4].get("due").is_none(), "{}", mine[4]);
    // Due by the end of the day: today's is due at the next midnight.
    let now = inbox["now"].as_i64().unwrap();
    let today = mine[1]["due"].as_i64().unwrap();
    assert!(today > now && today - now <= 86_400, "{today} {now}");
    assert!(inbox["overdue"].as_i64().unwrap() >= 1, "{inbox}");
    // Not in the counts the navigation adds up.
    assert!(inbox["counts"].get("overdue").is_none(), "{inbox}");

    // Told: with the app's folder, `elyra:due` runs here.
    let Ok(dir) = std::env::var("ELYRA_LARAVEL_DIR") else {
        eprintln!("not telling: set ELYRA_LARAVEL_DIR to run `php artisan elyra:due`");
        return;
    };
    artisan(&dir, "elyra:due");
    let late = told(&bob, &format!("{run} Late")).await;
    assert_eq!(late, [format!("Customer {run} Late is overdue")]);
    let today = told(&bob, &format!("{run} Today")).await;
    assert_eq!(today, [format!("Customer {run} Today is due today")]);
    // Tomorrow's: told only once it's the morning before (08:00 UTC).
    let hour = (now.rem_euclid(86_400)) / 3600;
    let tomorrow = told(&bob, &format!("{run} Tomorrow")).await;
    if hour >= 8 {
        assert_eq!(
            tomorrow,
            [format!("Customer {run} Tomorrow is due tomorrow")]
        );
    } else {
        assert!(tomorrow.is_empty(), "{tomorrow:?}");
    }
    assert!(told(&bob, &format!("{run} Later")).await.is_empty());
    // Once each.
    artisan(&dir, "elyra:due");
    assert_eq!(told(&bob, &format!("{run} Late")).await.len(), 1);
    // A moved date tells again.
    let _: Value = ada
        .invoke_ok(
            "customers_update",
            (ids["Late"], json!({ "due_on": day(-1) })),
        )
        .await;
    artisan(&dir, "elyra:due");
    assert_eq!(told(&bob, &format!("{run} Late")).await.len(), 2);
}
