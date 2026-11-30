//! RFC 0087 against a real Laravel app (scripts/laravel-backend.sh): many
//! rows deleted, `DELETE /api/customers` with `{ ids }`, answered by the
//! package's `elyraDestroyMany`: each row's policy, one transaction.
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
async fn customers_destroy_many(ctx: Ctx, ids: Vec<i64>) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .delete("/api/customers")
        .body(&json!({ "ids": ids }))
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
        customers_destroy_many,
        customers_list
    ]))
}

#[tokio::test]
async fn many_rows_deleted_over_laravel() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    let ada = app(&url);
    ada.get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = format!("Gone{stamp}");
    let mut ids = Vec::new();
    for name in ["A", "B", "Locked C"] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("{name} {run}"),
                    "email": format!("{}-gone-{stamp}@example.com", name.replace(' ', "").to_lowercase()),
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let missing = ids.iter().max().unwrap() + 1_000_000;

    // A user the policy refuses deletes nothing, and is told each row.
    let bob = app(&url);
    bob.get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let answer: Value = bob
        .invoke_ok("customers_destroy_many", (vec![ids[0], ids[1]],))
        .await;
    assert_eq!(answer["deleted"], 0, "{answer}");
    assert_eq!(
        answer["failed"][ids[0].to_string()],
        "You may not delete customers.",
        "{answer}"
    );

    // Ada deletes the two she may; the locked one and the missing one are told.
    let mut asked = ids.clone();
    asked.push(missing);
    let answer: Value = ada.invoke_ok("customers_destroy_many", (asked,)).await;
    assert_eq!(answer["deleted"], 2, "{answer}");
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
            (json!({ "search": run, "per_page": 10 }),),
        )
        .await;
    let left: Vec<i64> = page
        .data
        .iter()
        .map(|c| c["id"].as_i64().unwrap())
        .collect();
    assert_eq!(left, vec![ids[2]], "{:?}", page.data);

    // More than 500 ids in a request is refused.
    let many: Vec<i64> = (1..=501).collect();
    let too_many = ada
        .invoke_validation_errors("customers_destroy_many", (many,))
        .await
        .expect("a 422");
    assert!(too_many.contains_key("ids"), "{too_many:?}");
}
