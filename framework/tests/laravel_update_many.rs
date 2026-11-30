//! RFC 0086 against a real Laravel app (scripts/laravel-backend.sh): a set of
//! many rows, `PATCH /api/customers` with `{ ids, values }`, answered by the
//! package's `elyraUpdateMany`: only the given fields and the allowed
//! columns, validated with their rules, each row's policy, one transaction.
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
async fn customers_update_many(ctx: Ctx, ids: Vec<i64>, values: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .patch("/api/customers")
        .body(&json!({ "ids": ids, "values": values }))
        .json()
        .await?)
}

#[command]
async fn customers_list(ctx: Ctx, query: Value) -> elyra::Result<Page<Value>> {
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
        customers_update_many,
        customers_list
    ]))
}

#[tokio::test]
async fn many_rows_set_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let ada = app(&url);
    ada.get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();

    // A unique run, so the search narrows the list to this run's customers.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = format!("Many{stamp}");
    let mut ids = Vec::new();
    for name in ["A", "B", "Locked C"] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("{name} {run}"),
                    "email": format!("{}-{stamp}@example.com", name.replace(' ', "").to_lowercase()),
                    "credit": 10,
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let missing = ids.iter().max().unwrap() + 1_000_000;

    // One value for every row: the locked one and the missing one are told.
    let mut asked = ids.clone();
    asked.push(missing);
    let answer: Value = ada
        .invoke_ok(
            "customers_update_many",
            (asked, json!({ "credit": 75, "since": "2026-12-01" })),
        )
        .await;
    assert_eq!(answer["updated"], 2, "{answer}");
    assert_eq!(
        answer["failed"][ids[2].to_string()],
        "This customer is locked.",
        "{answer}"
    );
    assert_eq!(
        answer["failed"][missing.to_string()],
        "Not found.",
        "{answer}"
    );
    let page: Page<Value> = ada
        .invoke_ok(
            "customers_list",
            (json!({ "search": run, "sort": "id", "per_page": 10 }),),
        )
        .await;
    let credits: Vec<i64> = page
        .data
        .iter()
        .map(|c| c["credit"].as_i64().unwrap())
        .collect();
    assert_eq!(credits, vec![75, 75, 10], "{:?}", page.data);
    assert_eq!(page.data[0]["since"], "2026-12-01");
    // Only the given fields: the name is as it was.
    assert!(page.data[0]["name"].as_str().unwrap().starts_with("A "));

    // A column the controller doesn't allow refuses the request, a 422 for it.
    let refused = ada
        .invoke_validation_errors(
            "customers_update_many",
            (vec![ids[0]], json!({ "contract": "x.pdf" })),
        )
        .await
        .expect("a 422");
    assert!(refused.contains_key("contract"), "{refused:?}");

    // A field's own rule, as a form's 422.
    let invalid = ada
        .invoke_validation_errors(
            "customers_update_many",
            (vec![ids[0], ids[1]], json!({ "credit": "lots" })),
        )
        .await
        .expect("a 422");
    assert!(invalid.contains_key("credit"), "{invalid:?}");

    // A unique field can't be the same for many rows; for one, it can.
    let unique = ada
        .invoke_validation_errors(
            "customers_update_many",
            (
                vec![ids[0], ids[1]],
                json!({ "email": format!("same-{stamp}@example.com") }),
            ),
        )
        .await
        .expect("a 422");
    assert!(unique.contains_key("email"), "{unique:?}");
    let one: Value = ada
        .invoke_ok(
            "customers_update_many",
            (
                vec![ids[0]],
                json!({ "email": format!("one-{stamp}@example.com") }),
            ),
        )
        .await;
    assert_eq!(one["updated"], 1, "{one}");

    // More than 500 ids in a request is refused.
    let many: Vec<i64> = (1..=501).collect();
    let too_many = ada
        .invoke_validation_errors("customers_update_many", (many, json!({ "credit": 1 })))
        .await
        .expect("a 422");
    assert!(too_many.contains_key("ids"), "{too_many:?}");

    // A user the policy refuses gets every row back, and nothing changes.
    let bob = app(&url);
    bob.get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let answer: Value = bob
        .invoke_ok(
            "customers_update_many",
            (vec![ids[0], ids[1]], json!({ "credit": 1 })),
        )
        .await;
    assert_eq!(answer["updated"], 0, "{answer}");
    assert_eq!(
        answer["failed"][ids[0].to_string()],
        "You may not change customers.",
        "{answer}"
    );
}
