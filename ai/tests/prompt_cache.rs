//! Prompts the provider keeps the start of: where a request is marked, and
//! what the usage says.

mod common;

use common::{server, Answer};
use elyra_ai::{
    async_trait, json, Agent, Ai, AiFake, Attachment, Message, PromptCache, Provider, Result,
    StreamChunk, Tool, Value,
};

struct Clock;

#[async_trait]
impl Tool for Clock {
    fn name(&self) -> String {
        "clock".into()
    }
    fn description(&self) -> String {
        "The time.".into()
    }
    fn parameters(&self) -> Value {
        json!({ "type": "object", "properties": {} })
    }
    async fn call(&self, _: Value) -> Result<String> {
        Ok("12:00".into())
    }
}

fn answer(content: Value, stop: &str, usage: Value) -> Answer {
    let body = json!({ "content": content, "stop_reason": stop, "usage": usage });
    (200, "application/json", body.to_string())
}

fn text() -> Answer {
    answer(
        json!([{ "type": "text", "text": "ok" }]),
        "end_turn",
        json!({ "input_tokens": 5, "output_tokens": 1 }),
    )
}

fn claude(url: &str) -> Ai {
    Ai::builder()
        .provider_key(Provider::Anthropic, "key")
        .base_url(Provider::Anthropic, url)
        .default_provider(Provider::Anthropic)
        .retries(0)
        .build()
}

fn marks(body: &Value) -> usize {
    body.to_string().matches("cache_control").count()
}

#[tokio::test]
async fn nothing_is_marked_unasked() {
    let (url, seen) = server(vec![text()]).await;
    claude(&url)
        .chat()
        .instructions("Be brief.")
        .tool(Clock)
        .prompt("?")
        .await
        .unwrap();
    let body = &seen.lock()[0].body;
    assert_eq!(marks(body), 0);
    assert_eq!(body["system"], "Be brief.");
}

#[tokio::test]
async fn a_lone_question_keeps_what_the_next_one_shares_and_not_itself() {
    let (url, seen) = server(vec![text(), text()]).await;
    let ai = claude(&url);
    let doc = Attachment::from_bytes("The contract.", "text/plain");
    for question in ["Who signed?", "When?"] {
        ai.chat()
            .instructions("Read contracts.")
            .attach(doc.clone())
            .cache_prompt(PromptCache::FiveMinutes)
            .prompt(question)
            .await
            .unwrap();
    }
    let seen = seen.lock();
    let mark = json!({ "type": "ephemeral" });
    let body = &seen[0].body;
    assert_eq!(
        body["system"],
        json!([{ "type": "text", "text": "Read contracts.", "cache_control": mark }])
    );
    assert_eq!(body["messages"][0]["content"][0]["cache_control"], mark);
    assert_eq!(marks(body), 2);
    // The same up to the question: what makes the second one a hit.
    assert_eq!(body["system"], seen[1].body["system"]);
    assert_eq!(
        body["messages"][0]["content"][0],
        seen[1].body["messages"][0]["content"][0]
    );
}

#[tokio::test]
async fn a_conversation_and_a_tool_loop_are_kept_as_they_grow() {
    let call = answer(
        json!([{ "type": "tool_use", "id": "t1", "name": "clock", "input": {} }]),
        "tool_use",
        json!({ "input_tokens": 10, "output_tokens": 4, "cache_creation_input_tokens": 900 }),
    );
    let done = answer(
        json!([{ "type": "text", "text": "Noon." }]),
        "end_turn",
        json!({ "input_tokens": 3, "output_tokens": 2, "cache_read_input_tokens": 900, "cache_creation_input_tokens": 20 }),
    );
    let (url, seen) = server(vec![call, done, text()]).await;
    let ai = claude(&url);
    let reply = ai
        .chat()
        .tool(Clock)
        .cache_prompt(PromptCache::OneHour)
        .prompt("The time?")
        .await
        .unwrap();

    // The whole prompt of both steps, so a budget counts what was sent.
    let usage = reply.usage();
    assert_eq!(usage.input_tokens, 910 + 923);
    assert_eq!(usage.output_tokens, 6);
    assert_eq!(usage.cache_read_tokens, 900);
    assert_eq!(usage.cache_write_tokens, 920);
    assert_eq!(ai.tokens_used(), 910 + 923 + 6);

    ai.chat()
        .message(Message::user("Hi"))
        .message(Message::assistant("Hello"))
        .cache_prompt(PromptCache::FiveMinutes)
        .prompt("And?")
        .await
        .unwrap();

    let seen = seen.lock();
    let hour = json!({ "type": "ephemeral", "ttl": "1h" });
    for step in &seen[..2] {
        // No instructions: the last tool is where the shared part ends.
        assert_eq!(step.body["tools"][0]["cache_control"], hour);
        assert_eq!(step.body["cache_control"], hour);
        assert_eq!(marks(&step.body), 2);
    }
    // What went before is sent again as it was.
    assert_eq!(seen[0].body["messages"][0], seen[1].body["messages"][0]);
    assert_eq!(
        seen[2].body["cache_control"],
        json!({ "type": "ephemeral" })
    );
    assert_eq!(marks(&seen[2].body), 1);
}

#[tokio::test]
async fn at_most_four_places_are_marked() {
    let (url, seen) = server(vec![text()]).await;
    let file = |n: &str| Attachment::from_bytes(n.as_bytes(), "text/plain");
    claude(&url)
        .chat()
        .instructions("Compare.")
        .tool(Clock)
        .message(Message::user("One").attach(file("1")).attach(file("2")))
        .message(Message::assistant("Read."))
        .attach(file("3"))
        .attach(file("4"))
        .cache_prompt(PromptCache::FiveMinutes)
        .prompt("Differences?")
        .await
        .unwrap();
    let body = &seen.lock()[0].body;
    assert_eq!(marks(body), 3);
    assert!(body["messages"][2]["content"][1]["cache_control"].is_object());
}

fn sse(events: &[Value]) -> Answer {
    let body = events
        .iter()
        .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
        .collect();
    (200, "text/event-stream", body)
}

#[tokio::test]
async fn a_stream_is_marked_and_its_usage_read_too() {
    let events = [
        json!({ "type": "message_start", "message": { "usage": { "input_tokens": 7, "output_tokens": 1, "cache_read_input_tokens": 600, "cache_creation_input_tokens": 30 } } }),
        json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Hi" } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": { "output_tokens": 4 } }),
        json!({ "type": "message_stop" }),
    ];
    let (url, seen) = server(vec![sse(&events), sse(&events)]).await;
    let ai = claude(&url);
    let chat = || {
        ai.chat()
            .instructions("Be brief.")
            .cache_prompt(PromptCache::FiveMinutes)
    };
    let mut stream = chat().stream("Hello");
    let mut last = None;
    while let Some(chunk) = stream.next().await {
        if let StreamChunk::Done(usage) = chunk.unwrap() {
            last = Some(usage);
        }
    }
    let told = chat().on_text(|_, _| {}).prompt("Hello").await.unwrap();
    for usage in [last.unwrap(), told.usage()] {
        assert_eq!(usage.input_tokens, 637);
        assert_eq!(usage.output_tokens, 4);
        assert_eq!(usage.cache_read_tokens, 600);
        assert_eq!(usage.cache_write_tokens, 30);
    }
    for request in seen.lock().iter() {
        assert_eq!(marks(&request.body), 1);
    }
}

#[tokio::test]
async fn openai_isnt_told_and_what_it_kept_itself_is_counted() {
    let body = json!({
        "choices": [{ "message": { "content": "ok" }, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 2000, "completion_tokens": 3, "prompt_tokens_details": { "cached_tokens": 1920 } },
    });
    let (url, seen) = server(vec![(200, "application/json", body.to_string())]).await;
    let ai = Ai::builder()
        .provider_key(Provider::OpenAI, "key")
        .base_url(Provider::OpenAI, &url)
        .default_provider(Provider::OpenAI)
        .build();
    let reply = ai
        .chat()
        .instructions("Be brief.")
        .cache_prompt(PromptCache::FiveMinutes)
        .prompt("?")
        .await
        .unwrap();
    assert_eq!(marks(&seen.lock()[0].body), 0);
    assert_eq!(reply.usage().input_tokens, 2000);
    assert_eq!(reply.usage().cache_read_tokens, 1920);
}

struct Clerk;

impl Agent for Clerk {
    fn instructions(&self) -> String {
        "File things.".into()
    }
    fn cache_prompt(&self) -> Option<PromptCache> {
        Some(PromptCache::OneHour)
    }
}

#[tokio::test]
async fn an_agent_can_ask_for_it_and_the_fake_tells() {
    let fake = AiFake::new().text("Done.").usage(700, 3).cached(650, 0);
    let reply = Ai::fake(fake.clone())
        .prompt(&Clerk, "File it")
        .await
        .unwrap();
    assert_eq!(fake.requests()[0].cache_prompt, Some(PromptCache::OneHour));
    assert_eq!(reply.usage().cache_read_tokens, 650);
    assert_eq!(reply.usage().input_tokens, 700);
}
