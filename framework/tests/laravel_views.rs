//! RFC 0076 against a real Laravel app (scripts/laravel-backend.sh): a list's
//! saved views on the server, through the package's `Route::elyraViews()`:
//! the user's own on every machine, shared with the team by a user who may,
//! seen but not changed by one who may not, and a machine's views moved
//! there once. Skipped unless `ELYRA_LARAVEL_URL` says where the app is.
#![cfg(feature = "backend")]

use elyra::auth::Auth;
use elyra::backend::Backend;
use elyra::store::Store;
use elyra::testing::TestApp;
use elyra::views::{local_key, ViewChange, Views};
use elyra::App;
use serde_json::json;

async fn signed_in(url: &str, email: &str) -> TestApp {
    let app = TestApp::new(App::new().backend(Backend::new(url).views()));
    app.get::<Auth>().sign_in(email, "secret").await.unwrap();
    app
}

#[tokio::test]
async fn views_on_the_server() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        eprintln!("skipping: set ELYRA_LARAVEL_URL (see scripts/laravel-backend.sh)");
        return;
    };
    // A list of this run's own: the views table outlives a test.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let list = format!("invoices-{stamp}");

    let ada = signed_in(&url, "ada@example.com").await;
    let views = ada.get::<Views>();
    let empty = views.list(&list).await.unwrap();
    assert!(empty.data.is_empty() && empty.server && empty.can_share);

    // Saved, on the server: only RFC 0070's keys are kept.
    let open = views
        .save(
            &list,
            "Open",
            &json!({ "filters": { "status": ["open"] }, "bogus": 1 }),
            false,
        )
        .await
        .unwrap();
    let id = open["id"].as_str().unwrap().to_owned();
    assert_eq!(open["filters"]["status"][0], "open");
    assert!(open.get("bogus").is_none());
    assert_eq!(
        (open["mine"].as_bool(), open["shared"].as_bool()),
        (Some(true), Some(false))
    );

    // A name the list has is refused, per field.
    // (The bag, as JSON: the frontend's ValidationError.)
    let taken = views
        .save(&list, "Open", &json!({}), false)
        .await
        .unwrap_err()
        .to_string();
    let bag: serde_json::Value = serde_json::from_str(&taken).expect("a validation bag");
    assert!(
        bag["name"][0].as_str().unwrap().contains("has that name"),
        "{taken}"
    );

    // Renamed, saved again, and shared with the team.
    let change = ViewChange {
        name: Some("Open, large".into()),
        definition: Some(json!({ "filters": { "status": ["open"], "amount": { "min": 10000 } } })),
        shared: Some(true),
    };
    let shared = views.update(&list, &id, &change).await.unwrap();
    assert_eq!(
        (shared["name"].as_str(), shared["shared"].as_bool()),
        (Some("Open, large"), Some(true))
    );
    assert_eq!(shared["filters"]["amount"]["min"], 10000);

    // Bob may see the team's view, not change it, and not share one.
    let bob = signed_in(&url, "bob@example.com").await;
    let his = bob.get::<Views>();
    let seen = his.list(&list).await.unwrap();
    assert!(!seen.can_share);
    let team = seen
        .data
        .iter()
        .find(|v| v["id"] == id.as_str())
        .expect("the shared view");
    assert_eq!(
        (
            team["mine"].as_bool(),
            team["editable"].as_bool(),
            team["owner"].as_str()
        ),
        (Some(false), Some(false), Some("Ada"))
    );
    let refused = his.remove(&list, &id).await.unwrap_err();
    assert_eq!(refused.kind(), Some("denied"));
    let not_his = his
        .save(&list, "Mine for all", &json!({}), true)
        .await
        .unwrap_err();
    assert_eq!(not_his.kind(), Some("denied"));
    // His own is his alone.
    let private = his
        .save(&list, "Bob's", &json!({ "search": "x" }), false)
        .await
        .unwrap();
    let ada_sees = views.list(&list).await.unwrap();
    assert!(ada_sees.data.iter().all(|v| v["id"] != private["id"]));

    // Ada deletes the team's view; it's gone for Bob too.
    views.remove(&list, &id).await.unwrap();
    assert!(his
        .list(&list)
        .await
        .unwrap()
        .data
        .iter()
        .all(|v| v["id"] != id.as_str()));

    // A machine's views (RFC 0070's key) move to the server once, unshared.
    let moved = format!("customers-{stamp}");
    let store = ada.get::<Store>();
    store.set(
        local_key(&moved),
        json!([{ "name": "Mine on this machine", "filters": { "customer": "ada" } }]),
    );
    let after = views.list(&moved).await.unwrap();
    assert_eq!(after.data.len(), 1);
    assert_eq!(
        (
            after.data[0]["name"].as_str(),
            after.data[0]["shared"].as_bool()
        ),
        (Some("Mine on this machine"), Some(false))
    );
    assert!(store.get(&local_key(&moved)).is_none());
    for v in after.data {
        views
            .remove(&moved, v["id"].as_str().unwrap())
            .await
            .unwrap();
    }
    his.remove(&list, private["id"].as_str().unwrap())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_server_without_the_routes_keeps_them_on_the_machine() {
    let Ok(url) = std::env::var("ELYRA_LARAVEL_URL") else {
        return;
    };
    // The routes aren't at this path: a `404`, so the machine's.
    let app =
        TestApp::new(App::new().backend(Backend::new(&url).views_route("/api/elyra/nowhere")));
    app.get::<Auth>()
        .sign_in("ada@example.com", "secret")
        .await
        .unwrap();
    let views = app.get::<Views>();
    let list = format!("nowhere-{}", std::process::id());
    let saved = views
        .save(&list, "Here", &json!({ "search": "y" }), false)
        .await
        .unwrap();
    assert_eq!(saved["id"], "Here");
    let listed = views.list(&list).await.unwrap();
    assert!(!listed.server);
    assert_eq!(listed.data[0]["search"], "y");
    app.get::<Store>().delete(&local_key(&list));
}
