//! RFC 0110 against a real Laravel app (scripts/laravel-backend.sh): each
//! move of a customer's stage kept. A card on the board and the record's
//! stage say since when; *Waiting* longer than its three days is stale.
//! The list's times (`times=1`, by its search): how many entered each
//! stage, how many left it, how many are in it now and since when the
//! oldest, and the cycle from *New* to *Solved*; a period leaves out what
//! was before it. And `elyra:stage-moves --from-history` writes a
//! record's moves again from its history. With `ELYRA_LARAVEL_DIR` (where
//! the app is, to move time back with `php artisan tinker`); skipped
//! unless `ELYRA_LARAVEL_URL` says where the app is; CI starts one.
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
async fn customers_move(ctx: Ctx, id: i64, to: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/stage"))
        .body(&json!({ "to": to }))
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
async fn customers_list(ctx: Ctx, query: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/customers")
        .query(&query)
        .json()
        .await?)
}

fn app(url: &str) -> TestApp {
    TestApp::new(App::new().backend(Backend::new(url)).commands(commands![
        customers_store,
        customers_move,
        customers_stage,
        customers_list
    ]))
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn artisan(dir: &str, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The stage `key` of the times.
fn stage<'a>(times: &'a Value, key: &str) -> &'a Value {
    times["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == key)
        .unwrap_or_else(|| panic!("no {key}: {times}"))
}

/// The card `name` on the board, in whichever column.
fn card<'a>(board: &'a Value, name: &str) -> &'a Value {
    board["stages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["data"].as_array().unwrap())
        .find(|c| c["name"].as_str().unwrap_or_default().ends_with(name))
        .unwrap_or_else(|| panic!("no card {name}: {board}"))
}

#[tokio::test]
async fn stage_times_over_laravel() {
    let (Ok(url), Ok(dir)) = (
        std::env::var("ELYRA_LARAVEL_URL"),
        std::env::var("ELYRA_LARAVEL_DIR"),
    ) else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL and ELYRA_LARAVEL_DIR (see scripts/laravel-backend.sh)");
        return;
    };
    let ada = app(&url);
    ada.get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
    let run = format!("Times{}", now());

    // One waits, Two is solved, Three is new.
    let mut ids = std::collections::BTreeMap::new();
    for name in ["One", "Two", "Three"] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("{run} {name}"),
                    "email": format!("{}-{}@example.com", run.to_lowercase(), name.to_lowercase()),
                }),),
            )
            .await;
        ids.insert(name, made["id"].as_i64().unwrap());
    }
    for (name, to) in [
        ("One", "open"),
        ("One", "waiting"),
        ("Two", "open"),
        ("Two", "solved"),
    ] {
        let _: Value = ada
            .invoke_ok("customers_move", (ids[name], to.to_string()))
            .await;
    }

    // Since when: just now, not stale yet.
    let board: Value = ada
        .invoke_ok("customers_list", (json!({ "search": run, "board": 1 }),))
        .await;
    let one = card(&board, "One");
    assert!(
        (now() - one["stage_since"].as_i64().unwrap()).abs() <= 5,
        "{one}"
    );
    assert_eq!(one["stale"], false);

    // Four days on, *Waiting* is stale.
    let (one_id, two_id) = (ids["One"], ids["Two"]);
    artisan(
        &dir,
        &[
            "tinker",
            &format!("--execute=DB::table('elyra_stage_moves')->where('model', 'customers')->where('record', '{one_id}')->decrement('at', 345600);"),
        ],
    );
    let board: Value = ada
        .invoke_ok("customers_list", (json!({ "search": run, "board": 1 }),))
        .await;
    assert_eq!(card(&board, "One")["stale"], true, "{board}");
    let state: Value = ada.invoke_ok("customers_stage", (one_id,)).await;
    assert_eq!(state["stale"], true, "{state}");
    assert!(
        now() - state["since"].as_i64().unwrap() >= 345_600,
        "{state}"
    );

    // The times, the last 30 days.
    let times: Value = ada
        .invoke_ok("customers_list", (json!({ "search": run, "times": 1 }),))
        .await;
    let new = stage(&times, "new");
    assert_eq!(new["entered"], 3, "{times}");
    assert_eq!(new["left"], 2, "{times}");
    assert_eq!(new["now"], 1);
    assert!(new["median"].is_i64(), "{new}");
    assert_eq!(stage(&times, "open")["left"], 2);
    let waiting = stage(&times, "waiting");
    assert_eq!(waiting["now"], 1);
    assert_eq!(waiting["left"], 0);
    assert!(waiting["median"].is_null(), "{waiting}");
    assert!(
        now() - waiting["oldest"].as_i64().unwrap() >= 345_600,
        "{waiting}"
    );
    assert_eq!(stage(&times, "solved")["now"], 1);
    assert_eq!(times["cycle"]["count"], 1, "{times}");
    assert!(times["cycle"]["median"].as_i64().unwrap() >= 0);

    // The last day: One's moves were before it.
    let day = now() - 86_400;
    let times: Value = ada
        .invoke_ok(
            "customers_list",
            (json!({ "search": run, "times": 1, "from": day }),),
        )
        .await;
    assert_eq!(stage(&times, "new")["entered"], 2, "{times}");
    assert_eq!(stage(&times, "new")["left"], 1, "{times}");
    assert_eq!(times["from"], day);

    // Two's moves gone, and written again from its history.
    artisan(
        &dir,
        &[
            "tinker",
            &format!("--execute=DB::table('elyra_stage_moves')->where('model', 'customers')->where('record', '{two_id}')->delete();"),
        ],
    );
    let said = artisan(&dir, &["elyra:stage-moves", "--from-history"]);
    assert!(said.contains("moves written"), "{said}");
    let times: Value = ada
        .invoke_ok("customers_list", (json!({ "search": run, "times": 1 }),))
        .await;
    assert_eq!(times["cycle"]["count"], 1, "{times}");
    assert_eq!(stage(&times, "open")["left"], 2, "{times}");
    let state: Value = ada.invoke_ok("customers_stage", (two_id,)).await;
    assert!(state["since"].is_i64(), "{state}");
}
