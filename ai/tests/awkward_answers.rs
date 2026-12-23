//! Answers that aren't whole, and streams the network cuts up: what the
//! drivers make of them. Against a local server.

mod common;

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use elyra_ai::{
    async_trait, Ai, AiFake, Error, JsonSchema, Provider, Result, StreamChunk, Tool, WebSearch,
};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn ai(provider: Provider, url: &str) -> Ai {
    Ai::builder()
        .default_provider(provider)
        .provider_key(provider, "k")
        .base_url(provider, url)
        .retries(0)
        .build()
}

fn json_answer(body: Value) -> common::Answer {
    (200, "application/json", body.to_string())
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

/// A server that answers one request with `parts`, each written on its own,
/// and closes.
async fn in_parts(parts: Vec<Vec<u8>>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        socket.set_nodelay(true).unwrap();
        let _ = socket.read(&mut [0u8; 65536]).await;
        let head =
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
        socket.write_all(head.as_bytes()).await.unwrap();
        for part in parts {
            socket.write_all(&part).await.unwrap();
            socket.flush().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        }
    });
    url
}

/// `text` in two, split inside its first `å`.
fn split_letter(text: String) -> Vec<Vec<u8>> {
    let at = text.find('å').unwrap() + 1;
    let (a, b) = text.as_bytes().split_at(at);
    vec![a.to_vec(), b.to_vec()]
}

fn claude_delta(text: &str) -> Value {
    json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}})
}

/// Counts its calls.
struct Delete(Arc<AtomicUsize>);

#[async_trait]
impl Tool for Delete {
    fn name(&self) -> String {
        "delete".into()
    }
    fn description(&self) -> String {
        "Delete the records that match.".into()
    }
    fn parameters(&self) -> Value {
        json!({"type": "object", "properties": {"where": {"type": "string"}}})
    }
    async fn call(&self, args: Value) -> Result<String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        match args["where"].as_str() {
            Some("locked") => Err(Error::Tool("delete".into(), "it's locked".into())),
            _ => Ok("deleted".into()),
        }
    }
}

#[tokio::test]
async fn a_letter_split_between_two_packets_is_still_a_letter() {
    let claude = sse(&[
        json!({"type": "message_start", "message": {"usage": {"input_tokens": 1}}}),
        claude_delta("på plass"),
        json!({"type": "message_stop"}),
    ]);
    let openai =
        sse(&[json!({"choices": [{"delta": {"content": "på plass"}}]})]) + "data: [DONE]\n\n";
    for (provider, text) in [(Provider::Anthropic, claude), (Provider::OpenAI, openai)] {
        let url = in_parts(split_letter(text)).await;
        let got = ai(provider, &url).chat().stream("x").collect_text().await;
        assert_eq!(got.unwrap(), "på plass", "{provider:?}");
    }
}

#[tokio::test]
async fn a_stream_that_fails_or_breaks_off_is_an_error() {
    let failed = sse(&[
        claude_delta("Half an ans"),
        json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}}),
    ]);
    let url = in_parts(vec![failed.into_bytes()]).await;
    let err = ai(Provider::Anthropic, &url)
        .chat()
        .stream("x")
        .collect_text()
        .await;
    assert!(
        matches!(err, Err(Error::Api { status: 529, .. })),
        "{err:?}"
    );

    let failed = sse(&[
        json!({"choices": [{"delta": {"content": "Half"}}]}),
        json!({"error": {"message": "out of memory"}}),
    ]);
    let url = in_parts(vec![failed.into_bytes()]).await;
    let err = ai(Provider::OpenAI, &url)
        .chat()
        .stream("x")
        .collect_text()
        .await;
    assert!(
        matches!(&err, Err(Error::Api { status: 500, message }) if message == "out of memory"),
        "{err:?}"
    );

    for (provider, half) in [
        (Provider::Anthropic, claude_delta("Half an ans")),
        (
            Provider::OpenAI,
            json!({"choices": [{"delta": {"content": "Half an ans"}}]}),
        ),
    ] {
        let url = in_parts(vec![sse(&[half]).into_bytes()]).await;
        let err = ai(provider, &url).chat().stream("x").collect_text().await;
        assert!(
            matches!(err, Err(Error::Decode(_))),
            "{provider:?}: {err:?}"
        );
    }
}

#[tokio::test]
async fn an_endpoint_that_never_says_done_is_whole_at_its_finish_reason() {
    let text = sse(&[
        json!({"choices": [{"delta": {"content": "Hi"}}]}),
        json!({"choices": [{"delta": {}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 2, "completion_tokens": 1}}),
    ]);
    let url = in_parts(vec![text.trim_end().as_bytes().to_vec()]).await;
    let mut stream = ai(Provider::Compatible, &url).chat().model("m").stream("x");
    assert!(matches!(stream.next().await, Some(Ok(StreamChunk::Delta(t))) if t == "Hi"));
    assert!(matches!(
        stream.next().await,
        Some(Ok(StreamChunk::Done(u))) if (u.input_tokens, u.output_tokens) == (2, 1)
    ));
    assert!(!stream.cut_off());
}

/// What a provider answers when it stops at `stop`, with a call or a text.
fn claude(content: Value, stop: &str) -> common::Answer {
    json_answer(json!({"content": content, "stop_reason": stop, "usage": {}}))
}

fn openai(message: Value, finish: &str) -> common::Answer {
    json_answer(json!({"choices": [{"message": message, "finish_reason": finish}]}))
}

fn responses(output: Value, status: &str) -> common::Answer {
    json_answer(json!({"output": output, "status": status}))
}

#[tokio::test]
async fn no_tool_runs_from_a_turn_that_was_cut_off_or_is_to_be_discarded() {
    let call = json!([{"type": "tool_use", "id": "t", "name": "delete", "input": {}}]);
    let ran = Arc::new(AtomicUsize::new(0));

    for stop in ["max_tokens", "model_context_window_exceeded"] {
        let (url, _) = common::server(vec![claude(call.clone(), stop)]).await;
        let err = ai(Provider::Anthropic, &url)
            .chat()
            .tool(Delete(ran.clone()))
            .prompt("x")
            .await;
        assert!(matches!(err, Err(Error::CutOff)), "{stop}: {err:?}");
    }
    let (url, _) = common::server(vec![claude(call, "schema_enforcement_failed")]).await;
    let err = ai(Provider::Anthropic, &url)
        .chat()
        .tool(Delete(ran.clone()))
        .prompt("x")
        .await;
    assert!(matches!(err, Err(Error::Decode(_))), "{err:?}");

    let call =
        json!({"tool_calls": [{"id": "t", "function": {"name": "delete", "arguments": "{}"}}]});
    let (url, _) = common::server(vec![openai(call, "length")]).await;
    let err = ai(Provider::OpenAI, &url)
        .chat()
        .tool(Delete(ran.clone()))
        .prompt("x")
        .await;
    assert!(matches!(err, Err(Error::CutOff)), "{err:?}");

    let call =
        json!([{"type": "function_call", "call_id": "t", "name": "delete", "arguments": "{}"}]);
    let (url, _) = common::server(vec![responses(call, "incomplete")]).await;
    let err = ai(Provider::OpenAI, &url)
        .chat()
        .web_search(WebSearch::new())
        .tool(Delete(ran.clone()))
        .prompt("x")
        .await;
    assert!(matches!(err, Err(Error::CutOff)), "{err:?}");

    assert_eq!(ran.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_answer_cut_short_says_so() {
    let half = json!([{"type": "text", "text": "Half an ans"}]);
    let (url, _) = common::server(vec![
        claude(half.clone(), "max_tokens"),
        claude(half, "end_turn"),
        // Nothing but thinking: there is no answer to give.
        claude(
            json!([{"type": "thinking", "thinking": "", "signature": "s"}]),
            "max_tokens",
        ),
    ])
    .await;
    let ai_claude = ai(Provider::Anthropic, &url);
    let reply = ai_claude.chat().prompt("x").await.unwrap();
    assert_eq!((reply.text(), reply.cut_off()), ("Half an ans", true));
    assert!(!ai_claude.chat().prompt("x").await.unwrap().cut_off());
    let err = ai_claude.chat().prompt("x").await;
    assert!(matches!(err, Err(Error::CutOff)), "{err:?}");

    let (url, _) = common::server(vec![openai(json!({"content": "Half"}), "length")]).await;
    assert!(ai(Provider::OpenAI, &url)
        .chat()
        .prompt("x")
        .await
        .unwrap()
        .cut_off());

    let part = json!([{"type": "message", "content": [{"type": "output_text", "text": "Half"}]}]);
    let (url, _) = common::server(vec![responses(part, "incomplete")]).await;
    let openai_client = ai(Provider::OpenAI, &url);
    let searched = openai_client.chat().web_search(WebSearch::new());
    assert!(searched.prompt("x").await.unwrap().cut_off());

    let claude = sse(&[
        claude_delta("Half"),
        json!({"type": "message_delta", "delta": {"stop_reason": "max_tokens"}, "usage": {"output_tokens": 4}}),
        json!({"type": "message_stop"}),
    ]);
    let openai =
        sse(&[json!({"choices": [{"delta": {"content": "Half"}, "finish_reason": "length"}]})])
            + "data: [DONE]\n\n";
    for (provider, text) in [(Provider::Anthropic, claude), (Provider::OpenAI, openai)] {
        let url = in_parts(vec![text.into_bytes()]).await;
        let mut stream = ai(provider, &url).chat().stream("x");
        while let Some(chunk) = stream.next().await {
            chunk.unwrap();
        }
        assert!(stream.cut_off(), "{provider:?}");
    }
}

#[tokio::test]
async fn half_an_answer_is_not_cached() {
    let text = |t: &str| json!([{"type": "text", "text": t}]);
    let (url, _) = common::server(vec![
        claude(text("Half"), "max_tokens"),
        claude(text("Whole"), "end_turn"),
    ])
    .await;
    let ai = Ai::builder()
        .provider_key(Provider::Anthropic, "k")
        .base_url(Provider::Anthropic, &url)
        .cache(true)
        .build();
    assert_eq!(ai.chat().prompt("x").await.unwrap().text(), "Half");
    assert_eq!(ai.chat().prompt("x").await.unwrap().text(), "Whole");
    assert_eq!(
        ai.chat().prompt("x").await.unwrap().text(),
        "Whole",
        "cached"
    );
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
struct City {
    #[allow(dead_code)]
    name: String,
}

#[tokio::test]
async fn half_a_structured_answer_is_cut_off_not_undecodable() {
    let (url, _) = common::server(vec![claude(
        json!([{"type": "text", "text": "{\"na"}]),
        "max_tokens",
    )])
    .await;
    let err = ai(Provider::Anthropic, &url)
        .chat()
        .prompt_as::<City>("x")
        .await;
    assert!(matches!(err, Err(Error::CutOff)), "{err:?}");

    let call =
        json!({"tool_calls": [{"id": "t", "function": {"name": "respond", "arguments": "{\"na"}}]});
    let (url, _) = common::server(vec![openai(call, "length")]).await;
    let err = ai(Provider::OpenAI, &url)
        .chat()
        .prompt_as::<City>("x")
        .await;
    assert!(matches!(err, Err(Error::CutOff)), "{err:?}");
}

#[tokio::test]
async fn a_failed_call_is_marked_as_one_for_claude() {
    let call = |input: Value| {
        claude(
            json!([{"type": "tool_use", "id": "t", "name": "delete", "input": input}]),
            "tool_use",
        )
    };
    let (url, seen) = common::server(vec![
        call(json!({"where": "locked"})),
        call(json!({"where": "old"})),
        claude(json!([{"type": "text", "text": "ok"}]), "end_turn"),
    ])
    .await;
    let ran = Arc::new(AtomicUsize::new(0));
    ai(Provider::Anthropic, &url)
        .chat()
        .tool(Delete(ran))
        .prompt("x")
        .await
        .unwrap();
    let seen = seen.lock();
    let failed = &seen[1].body["messages"][2]["content"][0];
    assert_eq!(failed["is_error"], true);
    assert!(failed["content"].as_str().unwrap().contains("it's locked"));
    assert!(seen[2].body["messages"][4]["content"][0]
        .get("is_error")
        .is_none());
}

#[tokio::test]
async fn arguments_that_do_not_parse_never_reach_the_tool() {
    let call = |arguments: Value| {
        openai(
            json!({"tool_calls": [{"id": "t", "function": {"name": "delete", "arguments": arguments}}]}),
            "tool_calls",
        )
    };
    let (url, seen) = common::server(vec![
        call(json!("{\"where\": \"ol")),
        // No arguments, and an endpoint that sends the object itself.
        call(json!("")),
        call(json!({"where": "locked"})),
        openai(json!({"content": "ok"}), "stop"),
    ])
    .await;
    let ran = Arc::new(AtomicUsize::new(0));
    ai(Provider::OpenAI, &url)
        .chat()
        .tool(Delete(ran.clone()))
        .prompt("x")
        .await
        .unwrap();
    assert_eq!(ran.load(Ordering::SeqCst), 2);
    let seen = seen.lock();
    let told = |request: usize, message: usize| {
        seen[request].body["messages"][message]["content"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(told(1, 2).contains("aren't valid JSON"), "{}", told(1, 2));
    assert_eq!(told(2, 4), "deleted");
    assert!(told(3, 6).contains("it's locked"), "{}", told(3, 6));
}

#[tokio::test]
async fn the_token_limit_goes_by_the_name_the_endpoint_knows() {
    let whole = || openai(json!({"content": "ok"}), "stop");
    let (url, seen) = common::server(vec![whole(), whole()]).await;
    ai(Provider::OpenAI, &url)
        .chat()
        .max_tokens(9)
        .prompt("x")
        .await
        .unwrap();
    ai(Provider::Compatible, &url)
        .chat()
        .model("m")
        .max_tokens(9)
        .prompt("x")
        .await
        .unwrap();
    let seen = seen.lock();
    assert_eq!(seen[0].path, "/v1/chat/completions");
    assert_eq!(seen[0].header("authorization"), Some("Bearer k"));
    assert_eq!(seen[0].body["max_completion_tokens"], 9);
    assert!(seen[0].body.get("max_tokens").is_none());
    assert_eq!(seen[1].body["max_tokens"], 9);
    assert!(seen[1].body.get("max_completion_tokens").is_none());
}

#[tokio::test]
async fn a_stream_is_retried_and_counts_against_the_budget() {
    let text = sse(&[
        json!({"type": "message_start", "message": {"usage": {"input_tokens": 30}}}),
        claude_delta("Hi"),
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 20}}),
        json!({"type": "message_stop"}),
    ]);
    let (url, seen) = common::server(vec![
        (
            529,
            "application/json",
            json!({"error": {"message": "Overloaded"}}).to_string(),
        ),
        (200, "text/event-stream", text),
    ])
    .await;
    let ai = Ai::builder()
        .provider_key(Provider::Anthropic, "k")
        .base_url(Provider::Anthropic, &url)
        .retry_backoff(std::time::Duration::from_millis(1))
        .token_budget(50)
        .build();
    assert_eq!(ai.chat().stream("x").collect_text().await.unwrap(), "Hi");
    assert_eq!(seen.lock().len(), 2);
    let err = ai.chat().stream("x").collect_text().await;
    assert!(matches!(err, Err(Error::Budget)), "{err:?}");
}

#[tokio::test]
async fn the_fake_can_stop_short_too() {
    let fake = AiFake::new()
        .cut_off("Half")
        .cut_off("")
        .cut_off("{\"na")
        .cut_off("Half");
    let ai = Ai::fake(fake);
    assert!(ai.chat().prompt("x").await.unwrap().cut_off());
    assert!(matches!(ai.chat().prompt("x").await, Err(Error::CutOff)));
    assert!(matches!(
        ai.chat().prompt_as::<City>("x").await,
        Err(Error::CutOff)
    ));
    let mut stream = ai.chat().stream("x");
    while let Some(chunk) = stream.next().await {
        chunk.unwrap();
    }
    assert!(stream.cut_off());
}
