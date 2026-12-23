---
name: elyra-testing
description: Test an Elyra Framework app without a window — TestApp, invoke, validation errors, abilities, live queries, fakes (Queue, Storage, Dispatcher, Notifier, Store, Http, Ai, PusherFake), a signed-in Laravel backend, the assistant and MCP, and model factories. Use when writing or fixing tests in an Elyra app.
---

# Testing an Elyra app

`elyra::testing::TestApp` runs the app's commands through the real pipeline
(container, providers, middleware, validation) with no window.
Tests are `#[tokio::test]` and run with `cargo test`.

```rust
use elyra::testing::TestApp;

#[tokio::test]
async fn a_customer_needs_an_email() {
    let app = TestApp::new(App::new().commands(commands![customers_store]));
    let errors = app
        .invoke_validation_errors("customers_store", (input,))
        .await
        .expect("a validation bag");
    assert!(errors.contains_key("email"));
}
```

- Arguments are a tuple of what comes after `Ctx`: `()`, `(7,)`, `(a, b)`.
- `invoke::<T>` gives a `Result`, `invoke_ok::<T>` the value, `invoke_err`
  the message, `invoke_err_kind` the kind (`validation`, `offline`,
  `queued`, …).
- `invoke` goes through middleware; `name::run(ctx, ..)` is the function
  alone.
- **Neither checks `can = "…"`.** Abilities limit the page, not Rust callers,
  so `invoke` runs a command nobody is granted. Test them through the shell
  (`cargo add --dev rmp-serde`):

```rust
use elyra::testing::{http::Request, TestShell};

let shell = TestShell::new(app::build().prepare());
let req = Request::builder()
    .method("POST")
    .uri("elyra://localhost/__cmd/customers_destroy")
    .header("x-elyra-token", shell.token())
    .body(rmp_serde::to_vec(&(7,)).unwrap())
    .unwrap();
let res = shell.handle(req).await;
assert_eq!(res.headers()["x-elyra-error-kind"], "forbidden");
```

  `forbidden` is an ability the app doesn't grant, `denied` one the user or
  the window lacks. `rata check` finds an ability nothing grants.
- `assert_eq!(app::build().problems(), vec![])` checks the configuration in
  one line. Add it once per app.
- Build the app the way `main.rs` does (a function both call), so the test
  covers the wiring, and swap only what reaches outside.

## Fakes

`App::swap(..)` replaces a service after every provider has registered:

| Swap in | Then |
| --- | --- |
| `Queue::fake()` | `assert_pushed("job")`, `assert_pushed_with("job", \|p\| ..)`, `assert_nothing_pushed()` |
| `Storage::fake()` | `assert_exists`, `assert_contents` |
| `Dispatcher::fake()` | `assert_dispatched::<E>()`, `assert_dispatched_with(\|e: &E\| ..)` |
| `Notifier::fake()` | `assert_shown(\|n\| n.title == "…")`, `shown()`, `click(i)` |
| `Store::fake()` | the settings, in memory |
| `Http::fake(HttpFake::new().get(url, 200, json))` | `fake.assert_sent("GET", url)`; keep a clone of the `HttpFake` |
| `Ai::fake(AiFake::new().text("…"))` | `fake.requests()`, `fake.calls()`; see `elyra-ai-sdk` |
| `Microphone::fake(rate, channels, samples)` | a recording |

Read a swapped service back with `app.get::<Queue>()`. Your own trait swaps
with `swap_as::<dyn Mailer>(Arc::new(FakeMailer::default()))`.

## A signed-in Laravel backend

```rust
let fake = HttpFake::new()
    .post("https://crm.test/api/customers", 422, json!({ "errors": { "email": ["Taken."] } }));
let app = TestApp::new(
    App::new()
        .backend(Backend::new("https://crm.test"))
        .token_store(Arc::new(MemoryTokens::new().with("backend-token:https://crm.test", "1|token")))
        .commands(commands())
        .swap(Http::fake(fake.clone())),
);
```

Answer with what the API really sends (Laravel's `data`, `total`, `errors`);
`rata check --backend` compares the types with the real API. `.unreachable(
Method::Post, url)` is no network, for writes saved offline. `PusherFake`
stands in for broadcasting.

## Live queries, the assistant, MCP

```rust
let mut list = app.live::<Page<Customer>>("customers_index", (query,)).await;
app.invoke_ok::<Customer>("customers_store", (input,)).await;
assert_eq!(list.next().await.total, 1);                 // pushed, not asked for

let turn = app.assistant().prompt("Delete customer 7").await;   // declines when asked
assert_eq!(turn.asked(), ["customers_destroy"]);

let reply = app.mcp().call("customers_store", json!({ "input": { "name": "Ada" } })).await;
assert!(!reply.is_error, "{}", reply.text);
```

A live query that doesn't update in the test won't in the app: what it read
isn't seen by the model layer (`ctx.depends_on`, `db.touch`).

## Data

`User::factory().state(|u| u.admin = true).create_one(&db).await?` builds a
valid row; say only what the test is about. Give each test its own
database, so they can run at the same time.

## What a test here can't show

The window. After a change to a view, look at the running app
(`window_snapshot`, `matrix_screenshot`). Menus, the tray, shortcuts, OS
dialogs and the print dialog need a person: say that they weren't checked.

More: `search_docs` "testing", "HTTP client testing", "backend testing".
