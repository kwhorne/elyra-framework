//! The code in the skills `rata ai:install` gives coding agents
//! (`ratatosk/ai/skills/`: the AI SDK, testing, the desktop side) compiles
//! and does what the skill says. Change an example there, change it here.
#![cfg(all(
    feature = "ai",
    feature = "backend",
    feature = "tray",
    feature = "shortcuts"
))]

use elyra::ai::{async_trait, Ai, AiFake, AiProvider, JsonSchema, StreamChunk, Tool, Value};
use elyra::auth::MemoryTokens;
use elyra::http::{Http, HttpFake, Method};
use elyra::notifier::Notifier;
use elyra::queue::{Queue, QueueProvider};
use elyra::scheduler::SchedulerProvider;
use elyra::testing::TestApp;
use elyra::{
    command, commands, App, Backend, Ctx, EventBus, Menu, Placement, Submenu, SystemItem,
    TrayConfig, WindowConfig, Windows,
};
use serde_json::json;
use std::sync::Arc;

#[command(can = "notes.summarize")]
async fn summarize(ctx: Ctx, text: String) -> elyra::Result<String> {
    let reply = ctx
        .get::<Ai>()
        .chat()
        .instructions("Summarize in three sentences.")
        .max_tokens(1000)
        .prompt(text)
        .await
        .map_err(|e| elyra::Error::command(e.to_string()))?;
    Ok(reply.text().to_owned())
}
#[command]
async fn draft(ctx: Ctx, prompt: String) -> elyra::Result<String> {
    let bus = ctx.get::<EventBus>();
    let mut chunks = ctx.get::<Ai>().chat().stream(prompt);
    let mut whole = String::new();
    while let Some(chunk) = chunks.next().await {
        if let StreamChunk::Delta(piece) =
            chunk.map_err(|e| elyra::Error::command(e.to_string()))?
        {
            let _ = bus.emit("notes:draft", &piece);
            whole.push_str(&piece);
        }
    }
    Ok(whole)
}
struct FindCustomer;
#[async_trait]
impl Tool for FindCustomer {
    fn name(&self) -> String {
        "find_customer".into()
    }
    fn description(&self) -> String {
        "Find customers by a part of their name.".into()
    }
    fn parameters(&self) -> Value {
        json!({ "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] })
    }
    async fn call(&self, args: Value) -> elyra::ai::Result<String> {
        let name = args["name"].as_str().unwrap_or_default();
        Ok(format!("no customer matches {name}"))
    }
}
#[derive(serde::Deserialize, JsonSchema)]
#[schemars(crate = "elyra::ai::schemars")]
struct Label {
    label: String,
}

#[tokio::test]
async fn ai_snippets() {
    let fake = AiFake::new()
        .text("Short.")
        .text("A draft of it")
        .tool_call("find_customer", json!({ "name": "Ada" }))
        .text("Ada is customer 7.")
        .text(r#"{"label":"x"}"#);
    let app = TestApp::new(
        App::new()
            .provider(AiProvider)
            .commands(commands![summarize, draft])
            .allow_ability("notes.summarize")
            .swap(Ai::fake(fake.clone())),
    );
    assert_eq!(
        app.invoke_ok::<String>("summarize", ("long",)).await,
        "Short."
    );
    assert_eq!(
        app.invoke_ok::<String>("draft", ("long",)).await,
        "A draft of it"
    );
    let ai = app.get::<Ai>();
    ai.chat()
        .tool(FindCustomer)
        .max_steps(5)
        .prompt("Ada?")
        .await
        .unwrap();
    assert_eq!(fake.calls()[0].name, "find_customer");
    let l: Label = ai.chat().prompt_as("x").await.unwrap();
    assert_eq!(l.label, "x");
    assert!(fake.is_spent());
    let _ = Ai::builder()
        .base_url(elyra::ai::Provider::Anthropic, "https://x.test")
        .bearer(elyra::ai::Provider::Anthropic, || Some("t".to_string()))
        .build();
}
#[tokio::test]
async fn testing_snippets() {
    let url = "https://crm.test/api/customers";
    let fake = HttpFake::new()
        .post(url, 422, json!({ "errors": { "email": ["Taken."] } }))
        .unreachable(Method::Post, "https://crm.test/api/x");
    let app = TestApp::new(
        App::new()
            .backend(Backend::new("https://crm.test"))
            .token_store(Arc::new(
                MemoryTokens::new().with("backend-token:https://crm.test", "1|token"),
            ))
            .provider(QueueProvider::default())
            .swap(Queue::fake())
            .swap(Notifier::fake())
            .swap(elyra::Store::fake())
            .swap(Http::fake(fake.clone()))
            .commands(commands![summarize]),
    );
    app.get::<Queue>().assert_nothing_pushed();
    app.get::<Queue>().push("job", json!({}));
    app.get::<Queue>().assert_pushed("job");
    app.get::<Queue>()
        .assert_pushed_with("job", |p| p.is_object());
    assert!(app.get::<Notifier>().shown().is_empty());
}
#[tokio::test]
async fn ability_snippet() {
    use elyra::testing::{http::Request, TestShell};
    let shell = TestShell::new(App::new().commands(commands![summarize]).prepare());
    let req = Request::builder()
        .method("POST")
        .uri("elyra://localhost/__cmd/summarize")
        .header("x-elyra-token", shell.token())
        .body(rmp_serde::to_vec(&("x",)).unwrap())
        .unwrap();
    let res = shell.handle(req).await;
    assert_eq!(res.headers()["x-elyra-error-kind"], "forbidden");
    let shell = TestShell::new(
        App::new()
            .commands(commands![summarize])
            .allow_ability("notes.*")
            .provider(AiProvider)
            .swap(Ai::fake(AiFake::new().text("ok")))
            .prepare(),
    )
    .window(WindowConfig::new("preview").only_abilities(["invoices.view"]));
    let req = |s: &TestShell| {
        Request::builder()
            .method("POST")
            .uri("elyra://localhost/__cmd/summarize")
            .header("x-elyra-token", s.token())
            .body(rmp_serde::to_vec(&("x",)).unwrap())
            .unwrap()
    };
    assert_eq!(
        shell.handle_in("preview", req(&shell)).await.headers()["x-elyra-error-kind"],
        "denied"
    );
    assert_eq!(shell.handle(req(&shell)).await.status(), 200);
}
#[test]
fn desktop_snippets() {
    let app = App::new()
        .title("x")
        .size(900.0, 640.0)
        .min_size(1.0, 1.0)
        .transparent(true)
        .place(Placement::primary())
        .window(
            WindowConfig::new("label")
                .transparent(true)
                .place(Placement::other().fill())
                .only_abilities(["a.*"])
                .deny(elyra::security::Capability::Assistant),
        )
        .menu(
            Menu::new().submenu(
                Submenu::new("Edit")
                    .id("edit")
                    .replaces_edit()
                    .system(SystemItem::Cut)
                    .system(SystemItem::Copy)
                    .system(SystemItem::Paste)
                    .system(SystemItem::SelectAll)
                    .system(SystemItem::Print),
            ),
        )
        .tray(TrayConfig::new())
        .stay_in_tray()
        .global_shortcut("CmdOrCtrl+Shift+P")
        .provider(QueueProvider::with_workers(1))
        .provider(SchedulerProvider);
    assert_eq!(app.problems(), vec![]);
    // Named by the skill; there's no window here to ask.
    async fn _moves(windows: &Windows) {
        let screens = windows.screens(None).await;
        windows.place(Some("label"), Placement::on(&screens[0].id));
    }
}
