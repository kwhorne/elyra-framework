//! RFC 0088 against a real Laravel app (scripts/laravel-backend.sh): the
//! trash of a SoftDeletes model, `elyraList`'s `trashed` and the package's
//! `elyraRestoreMany`, each row's `restore` policy.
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
async fn customers_restore_many(ctx: Ctx, ids: Vec<i64>) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post("/api/customers/restore")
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
        customers_restore_many,
        customers_list
    ]))
}

fn ids_of(page: &Page<Value>) -> Vec<i64> {
    page.data
        .iter()
        .map(|c| c["id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn the_trash_over_laravel() {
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
    let run = format!("Trash{stamp}");
    let mut ids = Vec::new();
    for name in ["A", "B", "C"] {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("{name} {run}"),
                    "email": format!("{}-trash-{stamp}@example.com", name.to_lowercase()),
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let list = |trashed: Option<&str>| {
        let mut q = json!({ "search": run, "sort": "id", "per_page": 10 });
        if let Some(t) = trashed {
            q["trashed"] = json!(t);
        }
        q
    };

    // Two deleted: out of the list, in the trash.
    let _: Value = ada
        .invoke_ok("customers_destroy_many", (vec![ids[0], ids[1]],))
        .await;
    let page: Page<Value> = ada.invoke_ok("customers_list", (list(None),)).await;
    assert_eq!(ids_of(&page), vec![ids[2]]);
    let trash: Page<Value> = ada.invoke_ok("customers_list", (list(Some("only")),)).await;
    assert_eq!(ids_of(&trash), vec![ids[0], ids[1]]);
    assert!(
        trash.data[0]["deleted_at"].is_string(),
        "{:?}",
        trash.data[0]
    );
    let all: Page<Value> = ada.invoke_ok("customers_list", (list(Some("with")),)).await;
    assert_eq!(ids_of(&all), ids);

    // A user who may not restore is told, row by row.
    let bob = app(&url);
    bob.get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let answer: Value = bob
        .invoke_ok("customers_restore_many", (vec![ids[0]],))
        .await;
    assert_eq!(answer["restored"], 0, "{answer}");
    assert_eq!(
        answer["failed"][ids[0].to_string()],
        "You may not restore customers.",
        "{answer}"
    );

    // Ada restores one; one that isn't deleted is said.
    let answer: Value = ada
        .invoke_ok("customers_restore_many", (vec![ids[0], ids[2]],))
        .await;
    assert_eq!(answer["restored"], 1, "{answer}");
    assert_eq!(
        answer["failed"][ids[2].to_string()],
        "Not deleted.",
        "{answer}"
    );
    let page: Page<Value> = ada.invoke_ok("customers_list", (list(None),)).await;
    assert_eq!(ids_of(&page), vec![ids[0], ids[2]]);
}
