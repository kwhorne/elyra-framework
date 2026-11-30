//! RFC 0092 against a real Laravel app (scripts/laravel-backend.sh): a
//! customer's comments through the package's `Route::elyraComments()`:
//! posted with a mention that notifies, read a page at a time, changed only
//! by their author, and an empty one refused.
//! Skipped unless `ELYRA_LARAVEL_URL` says where the app is; CI starts one.
#![cfg(feature = "backend")]

use elyra::auth::Auth;
use elyra::backend::Backend;
use elyra::testing::TestApp;
use elyra::{command, commands, App, Ctx};
use serde::Serialize;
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

/// What `make:resource --backend --comments` generates.
#[command]
async fn customers_comments(ctx: Ctx, id: i64, before: Option<i64>) -> elyra::Result<Vec<Value>> {
    #[derive(Serialize)]
    struct Before {
        before: Option<i64>,
    }
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/comments"))
        .query(&Before { before })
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

#[command]
async fn customers_comment_edit(
    ctx: Ctx,
    id: i64,
    comment: i64,
    body: String,
) -> elyra::Result<Value> {
    Ok(ctx
        .get::<Backend>()
        .patch(format!("/api/customers/{id}/comments/{comment}"))
        .body(&json!({ "body": body }))
        .json()
        .await?)
}

#[command]
async fn customers_comment_delete(ctx: Ctx, id: i64, comment: i64) -> elyra::Result<()> {
    ctx.get::<Backend>()
        .delete(format!("/api/customers/{id}/comments/{comment}"))
        .send()
        .await?;
    Ok(())
}

#[command]
async fn customers_comment_people(ctx: Ctx, id: i64, search: String) -> elyra::Result<Vec<Value>> {
    Ok(ctx
        .get::<Backend>()
        .get(format!("/api/customers/{id}/comments/people"))
        .query(&json!({ "search": search }))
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
        customers_comments,
        customers_comment,
        customers_comment_edit,
        customers_comment_delete,
        customers_comment_people,
        notifications_index
    ]))
}

/// The notifications about comment `id`.
fn about(list: &Value, id: &Value) -> Vec<Value> {
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| &n["data"]["comment"] == id)
        .cloned()
        .collect()
}

#[tokio::test]
async fn a_customers_comments_over_laravel() {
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
    let customer: Value = ada
        .invoke_ok(
            "customers_store",
            (json!({
                "name": format!("Comments {stamp}"),
                "email": format!("comments-{stamp}@example.com"),
            }),),
        )
        .await;
    let id = customer["id"].as_i64().unwrap();

    // Who Ada may mention: the users who may see the customer.
    let people: Vec<Value> = ada
        .invoke_ok("customers_comment_people", (id, "bo".to_string()))
        .await;
    assert_eq!(people, [json!({ "id": bob_id, "name": "Bob" })]);

    // Ada asks Bob: the comment, its mention, and Bob is told.
    let asked: Value = ada
        .invoke_ok(
            "customers_comment",
            (
                id,
                format!("  @[Bob]({bob_id}), can you check the address?  "),
            ),
        )
        .await;
    assert_eq!(asked["author"]["name"], "Ada", "{asked}");
    assert_eq!(
        asked["body"],
        format!("@[Bob]({bob_id}), can you check the address?")
    );
    assert_eq!(asked["mentions"], json!([{ "id": bob_id, "name": "Bob" }]));
    let told: Value = bob.invoke_ok("notifications_index", ()).await;
    let mine = about(&told, &asked["id"]);
    assert_eq!(mine.len(), 1, "{told}");
    assert_eq!(
        mine[0]["data"]["title"],
        format!("Ada mentioned you on Comments {stamp}")
    );
    assert_eq!(mine[0]["data"]["body"], "@Bob, can you check the address?");
    assert_eq!(mine[0]["data"]["url"], format!("/customers/{id}"));

    // Bob reads and answers; he may not change Ada's.
    let answer: Value = bob
        .invoke_ok("customers_comment", (id, "Done, it's right.".to_string()))
        .await;
    let all: Vec<Value> = bob.invoke_ok("customers_comments", (id, None::<i64>)).await;
    assert_eq!(
        all.iter().map(|c| c["id"].clone()).collect::<Vec<_>>(),
        [answer["id"].clone(), asked["id"].clone()]
    );
    let older: Vec<Value> = bob
        .invoke_ok("customers_comments", (id, answer["id"].as_i64()))
        .await;
    assert_eq!(older.len(), 1);
    let refused = bob
        .invoke_err(
            "customers_comment_edit",
            (id, asked["id"].as_i64().unwrap(), "mine now".to_string()),
        )
        .await;
    assert!(!refused.is_empty());

    // Ada edits hers: Bob isn't told twice of the same mention.
    let edited: Value = ada
        .invoke_ok(
            "customers_comment_edit",
            (
                id,
                asked["id"].as_i64().unwrap(),
                format!("@[Bob]({bob_id}), the address and the phone?"),
            ),
        )
        .await;
    assert!(edited["edited_at"].is_number(), "{edited}");
    let told: Value = bob.invoke_ok("notifications_index", ()).await;
    assert_eq!(about(&told, &asked["id"]).len(), 1);

    // Bob deletes his own; an empty comment is refused.
    let _: () = bob
        .invoke_ok(
            "customers_comment_delete",
            (id, answer["id"].as_i64().unwrap()),
        )
        .await;
    let left: Vec<Value> = ada.invoke_ok("customers_comments", (id, None::<i64>)).await;
    assert_eq!(left.len(), 1);
    let empty = ada
        .invoke_err("customers_comment", (id, "   ".to_string()))
        .await;
    // Laravel trims it to nothing first: its `required` says so.
    assert!(empty.contains("body"), "{empty}");
}
