//! RFC 0094 against a real Laravel app (scripts/laravel-backend.sh): who
//! watches a customer, through the package's `Route::elyraWatchers()`: its
//! maker watches it, another user asks to; each is told when someone else
//! changes it or comments on it, never of their own, not twice for a
//! mention, and once for a change to many.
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
async fn customers_update_many(ctx: Ctx, ids: Vec<i64>, values: Value) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .patch("/api/customers")
        .body(&json!({ "ids": ids, "values": values }))
        .json()
        .await?)
}

#[command]
async fn customers_comment(ctx: Ctx, id: i64, body: String) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .post(format!("/api/customers/{id}/comments"))
        .body(&json!({ "body": body }))
        .json()
        .await?)
}

/// What `make:resource --backend --watch` generates.
#[command]
async fn customers_watching(ctx: Ctx, id: i64) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/watchers"))
        .json()
        .await?)
}

#[command]
async fn customers_watch(ctx: Ctx, id: i64, on: bool) -> elyra::Result<Value> {
    let backend = ctx.get::<Backend>();
    let path = format!("/api/customers/{id}/watchers");
    let request = if on {
        backend.put(path)
    } else {
        backend.delete(path)
    };
    Ok(request.json().await?)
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
        customers_update_many,
        customers_comment,
        customers_watching,
        customers_watch,
        notifications_index
    ]))
}

/// The notifications about customer `id` saying `action`.
async fn told(app: &TestApp, id: i64, action: &str) -> Vec<Value> {
    let list: Value = app.invoke_ok("notifications_index", ()).await;
    let record = id.to_string();
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| {
            n["data"]["record"].as_str() == Some(record.as_str()) && n["data"]["action"] == action
        })
        .cloned()
        .collect()
}

/// The notices of a change to two customers at once.
async fn many(app: &TestApp) -> Vec<Value> {
    let list: Value = app.invoke_ok("notifications_index", ()).await;
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| {
            n["data"]["count"] == 2 && n["data"]["title"] == "Ada changed 2 customers you watch"
        })
        .cloned()
        .collect()
}

#[tokio::test]
async fn watching_a_customer_over_laravel() {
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
    bob.get::<Auth>()
        .sign_in("bob@example.com", "secret")
        .await
        .unwrap();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let mut ids = Vec::new();
    for n in 1..=3 {
        let made: Value = ada
            .invoke_ok(
                "customers_store",
                (json!({
                    "name": format!("Watched {n} {stamp}"),
                    "email": format!("watched-{n}-{stamp}@example.com"),
                }),),
            )
            .await;
        ids.push(made["id"].as_i64().unwrap());
    }
    let id = ids[0];

    // Its maker watches it; Bob asks to.
    let mine: Value = ada.invoke_ok("customers_watching", (id,)).await;
    assert_eq!(mine, json!({ "watching": true, "count": 1 }));
    let his: Value = bob.invoke_ok("customers_watching", (id,)).await;
    assert_eq!(his, json!({ "watching": false, "count": 1 }));
    let his: Value = bob.invoke_ok("customers_watch", (id, true)).await;
    assert_eq!(his, json!({ "watching": true, "count": 2 }));

    // Ada changes it: Bob is told what, Ada isn't told of her own.
    let _: Value = ada
        .invoke_ok("customers_update_many", (vec![id], json!({ "credit": 70 })))
        .await;
    let changed = told(&bob, id, "updated").await;
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(
        changed[0]["data"]["title"],
        format!("Ada changed customer Watched 1 {stamp}")
    );
    assert!(
        changed[0]["data"]["body"]
            .as_str()
            .unwrap()
            .contains("Credit: "),
        "{changed:?}"
    );
    assert_eq!(changed[0]["data"]["url"], format!("/customers/{id}"));
    assert!(told(&ada, id, "updated").await.is_empty());

    // Bob comments: Ada is told. Bob mentions her: the mention says it, once.
    let _: Value = bob
        .invoke_ok("customers_comment", (id, "Credit looks right.".to_string()))
        .await;
    let commented = told(&ada, id, "commented").await;
    assert_eq!(commented.len(), 1, "{commented:?}");
    assert_eq!(
        commented[0]["data"]["title"],
        format!("Bob commented on customer Watched 1 {stamp}")
    );
    assert_eq!(commented[0]["data"]["body"], "Credit looks right.");
    let _: Value = bob
        .invoke_ok(
            "customers_comment",
            (id, format!("@[Ada]({ada_id}), and the address?")),
        )
        .await;
    assert_eq!(told(&ada, id, "commented").await.len(), 1);

    // A change to many is one notice for the ones Bob watches.
    for other in &ids[1..] {
        let _: Value = bob.invoke_ok("customers_watch", (*other, true)).await;
    }
    let before = many(&bob).await;
    let _: Value = ada
        .invoke_ok(
            "customers_update_many",
            (ids[1..].to_vec(), json!({ "credit": 90 })),
        )
        .await;
    let after = many(&bob).await;
    let new: Vec<&Value> = after
        .iter()
        .filter(|n| !before.iter().any(|b| b["id"] == n["id"]))
        .collect();
    assert_eq!(new.len(), 1, "{after:?}");
    assert_eq!(new[0]["data"]["url"], "/customers");
    assert!(told(&bob, ids[1], "updated").await.is_empty());

    // Bob stops: he isn't told any more.
    let his: Value = bob.invoke_ok("customers_watch", (id, false)).await;
    assert_eq!(his, json!({ "watching": false, "count": 1 }));
    let _: Value = ada
        .invoke_ok("customers_update_many", (vec![id], json!({ "credit": 80 })))
        .await;
    assert_eq!(told(&bob, id, "updated").await.len(), 1);
}
