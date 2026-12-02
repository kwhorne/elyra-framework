//! RFC 0108 against a real Laravel app (scripts/laravel-backend.sh): the
//! customers as a board, by their stages (RFC 0107). Each stage's count and
//! first page by the list's search and filters, in one answer; the cards'
//! `stage_next`; the order in a column (due first); a closed stage folded
//! to its latest few; one column's next page. Skipped unless
//! `ELYRA_LARAVEL_URL` says where the app is; CI starts one.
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
async fn customers_board(ctx: Ctx, query: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get("/api/customers")
        .query(&query)
        .query(&[("board", "1")])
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

fn app(url: &str) -> TestApp {
    TestApp::new(App::new().backend(Backend::new(url)).commands(commands![
        customers_store,
        customers_board,
        customers_move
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

/// A column of the board, by its stage's key.
fn column<'a>(board: &'a Value, key: &str) -> &'a Value {
    board["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == key)
        .unwrap_or_else(|| panic!("no column {key}: {board}"))
}

/// The cards' names in a column, the run's prefix taken off.
fn names(board: &Value, key: &str) -> Vec<String> {
    column(board, key)["data"]
        .as_array()
        .unwrap()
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
        .collect()
}

/// A customer of this run, Bob's, due on `due`: its id.
async fn make(ada: &TestApp, run: &str, bob_id: &str, name: &str, due: Option<&str>) -> i64 {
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
    made["id"].as_i64().unwrap()
}

#[tokio::test]
async fn board_over_laravel() {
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
    let run = format!("Board{stamp}");
    let mut ids = std::collections::BTreeMap::new();
    // New: Alpha. In progress: Late (due long ago), Soon (due later), Plain
    // (no date), made in that order. Solved: seven, Done0..Done6.
    for (name, due) in [
        ("Alpha", None),
        ("Plain", None),
        ("Soon", Some("2999-01-01")),
        ("Late", Some("2000-01-01")),
    ] {
        ids.insert(name.to_string(), make(&ada, &run, &bob_id, name, due).await);
    }
    for name in ["Plain", "Soon", "Late"] {
        let _: Value = ada
            .invoke_ok("customers_move", (ids[name], "open".to_string()))
            .await;
    }
    for i in 0..7 {
        let name = format!("Done{i}");
        let id = make(&ada, &run, &bob_id, &name, None).await;
        let _: Value = ada
            .invoke_ok("customers_move", (id, "open".to_string()))
            .await;
        let _: Value = ada
            .invoke_ok("customers_move", (id, "solved".to_string()))
            .await;
        ids.insert(name, id);
    }

    // One answer: each stage, in order, its count and first page; the
    // list's default sort, by the key, isn't a column's order.
    let board: Value = ada
        .invoke_ok(
            "customers_board",
            (json!({ "search": run, "sort": "id", "direction": "asc" }),),
        )
        .await;
    let keys: Vec<&str> = board["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        ["new", "open", "waiting", "signed", "solved"],
        "{board}"
    );
    assert_eq!(column(&board, "new")["count"], 1);
    assert_eq!(column(&board, "open")["label"], "In progress");
    assert_eq!(column(&board, "waiting")["count"], 0);
    // Due first, soonest first, then the undated newest first.
    assert_eq!(names(&board, "open"), ["Late", "Soon", "Plain"], "{board}");
    // A closed stage: its count, and its latest five.
    let solved = column(&board, "solved");
    assert_eq!(solved["closed"], true);
    assert_eq!(solved["count"], 7);
    assert_eq!(
        names(&board, "solved"),
        ["Done6", "Done5", "Done4", "Done3", "Done2"],
        "{board}"
    );
    // Each card says where this user may move it.
    let alpha = &column(&board, "new")["data"][0];
    assert_eq!(alpha["stage_next"], json!(["open"]), "{alpha}");
    let late = &column(&board, "open")["data"][0];
    assert_eq!(late["stage_next"], json!(["waiting", "solved"]), "{late}");
    // Bob may move none.
    let theirs: Value = bob
        .invoke_ok("customers_board", (json!({ "search": run }),))
        .await;
    assert_eq!(column(&theirs, "new")["data"][0]["stage_next"], json!([]));

    // The list's filters narrow it: only the ones due long ago.
    let overdue: Value = ada
        .invoke_ok(
            "customers_board",
            (json!({ "search": run, "filters": { "due_on": ["overdue"] } }),),
        )
        .await;
    assert_eq!(names(&overdue, "open"), ["Late"], "{overdue}");
    assert_eq!(column(&overdue, "solved")["count"], 0);

    // One column's next page: the solved ones after the first two.
    let more: Value = ada
        .invoke_ok(
            "customers_board",
            (json!({ "search": run, "stage": "solved", "per_stage": 2, "page": 2 }),),
        )
        .await;
    assert_eq!(more["stages"].as_array().unwrap().len(), 1, "{more}");
    assert_eq!(names(&more, "solved"), ["Done4", "Done3"], "{more}");

    // A move shows on the board.
    let _: Value = ada
        .invoke_ok("customers_move", (ids["Alpha"], "open".to_string()))
        .await;
    let board: Value = ada
        .invoke_ok("customers_board", (json!({ "search": run }),))
        .await;
    assert_eq!(column(&board, "new")["count"], 0);
    assert_eq!(column(&board, "open")["count"], 4);
}
