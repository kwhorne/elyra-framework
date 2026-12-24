use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    attachment::{Content, Data},
    client::Ai,
    error::{Error, Result},
    message::{Message, Role},
    openai::error_message,
    provider_tool::{ProviderTool, CODE_EXECUTION},
    request::TextRequest,
    response::{Citation, Response, Usage},
    sse::DataLines,
    stream::{OnText, StreamChunk},
    tool::{run_call, Tool},
};

/// The API version this driver speaks. From 2026-10-21 the Messages API
/// rejects `temperature`, `top_p` and `top_k` on every model.
const VERSION: &str = "2026-10-21";

/// Build the top-level `system` text and the user/assistant message list.
pub(crate) fn initial_messages(req: &TextRequest) -> Result<(String, Vec<Value>)> {
    let mut system = req.system.clone().unwrap_or_default();
    let mut messages: Vec<Value> = Vec::new();
    for m in &req.messages {
        match m.role {
            Role::System => {
                if !system.is_empty() {
                    system.push('\n');
                }
                system.push_str(&m.content);
            }
            Role::User | Role::Assistant => {
                messages.push(json!({"role": m.role.as_str(), "content": content_of(m)?}));
            }
        }
    }
    Ok((system, messages))
}

/// A message's content: its text, or with attachments a block for each and
/// then the text, the order Claude reads best.
fn content_of(m: &Message) -> Result<Value> {
    if m.attachments.is_empty() {
        return Ok(json!(m.content));
    }
    let source = |data: Data| match data {
        Data::Base64 { media_type, data } => {
            json!({"type": "base64", "media_type": media_type, "data": data})
        }
        Data::Url(url) => json!({"type": "url", "url": url}),
    };
    let mut blocks = Vec::new();
    for a in &m.attachments {
        let mut block = match a.content()? {
            Content::Image(data) => {
                // An image has no title; with several, its name says which.
                if let Some(name) = a.label().filter(|_| m.attachments.len() > 1) {
                    blocks.push(json!({"type": "text", "text": format!("{name}:")}));
                }
                blocks.push(json!({"type": "image", "source": source(data)}));
                continue;
            }
            Content::Pdf(data) => json!({"type": "document", "source": source(data)}),
            Content::Text(text) => json!({
                "type": "document",
                "source": {"type": "text", "media_type": "text/plain", "data": text},
            }),
        };
        if let Some(name) = a.label() {
            block["title"] = json!(name);
        }
        blocks.push(block);
    }
    // An empty text block is refused.
    if !m.content.is_empty() {
        blocks.push(json!({"type": "text", "text": m.content}));
    }
    Ok(Value::Array(blocks))
}

/// The request body both [`run`] and [`stream`] start from. A temperature is
/// never sent: Claude samples at its defaults (see [`warn_temperature`]).
fn base_body(req: &TextRequest, system: &str, messages: &[Value], tools: &[Value]) -> Value {
    warn_temperature(req);
    let mut body = json!({
        "model": req.model,
        "max_tokens": req.max_tokens,
        "messages": messages,
    });
    if !system.is_empty() {
        body["system"] = json!(system);
    }
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    if let Some(keep) = req.cache_prompt {
        mark_for_cache(&mut body, &keep.control());
    }
    body
}

/// Mark what the next request will start with too (`Chat::cache_prompt`), at
/// most three of the four places a request may have:
///
/// - the instructions, which hold the tools before them; the last tool when
///   there are none;
/// - the last attachment, so another question about a file finds it;
/// - the conversation so far, moved along by the API itself. Left out for a
///   lone question without tools: nothing would go on from it, and a write
///   costs more than reading it plain.
fn mark_for_cache(body: &mut Value, control: &Value) {
    if let Some(system) = body["system"].as_str() {
        body["system"] = json!([{"type": "text", "text": system, "cache_control": control}]);
    } else if let Some(tool) = body["tools"].as_array_mut().and_then(|t| t.last_mut()) {
        tool["cache_control"] = control.clone();
    }
    let attachment = body["messages"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter(|m| m["role"] == "user")
        .filter_map(|m| m["content"].as_array_mut())
        .flatten()
        .filter(|b| b["type"] == "image" || b["type"] == "document")
        .last();
    if let Some(block) = attachment {
        block["cache_control"] = control.clone();
    }
    let goes_on =
        body["tools"].is_array() || body["messages"].as_array().is_some_and(|m| m.len() > 1);
    if goes_on {
        body["cache_control"] = control.clone();
    }
}

/// `usage` as Anthropic reports it: `input_tokens` there is only what was
/// neither read from the cache nor written to it, so the prompt is the sum.
fn usage_of(usage: &Value) -> Usage {
    let count = |key: &str| usage[key].as_u64().unwrap_or(0) as u32;
    let read = count("cache_read_input_tokens");
    let write = count("cache_creation_input_tokens");
    Usage {
        input_tokens: count("input_tokens") + read + write,
        output_tokens: count("output_tokens"),
        cache_read_tokens: read,
        cache_write_tokens: write,
    }
}

/// Say once per process that a temperature set for Anthropic isn't sent.
fn warn_temperature(req: &TextRequest) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if req.temperature.is_some() {
        ONCE.call_once(|| {
            eprintln!(
                "elyra-ai: temperature is ignored for Anthropic; \
                 Claude models sample at their defaults"
            );
        });
    }
}

/// `schema` as structured outputs accept it: every object closed with
/// `additionalProperties: false`, and the constraints the API refuses
/// (number and length bounds, unknown formats) moved into the description,
/// where the model still reads them.
fn output_schema(schema: &Value) -> Value {
    const FORMATS: [&str; 10] = [
        "date-time",
        "time",
        "date",
        "duration",
        "email",
        "hostname",
        "uri",
        "ipv4",
        "ipv6",
        "uuid",
    ];
    const BOUNDS: [&str; 9] = [
        "minimum",
        "maximum",
        "exclusiveMinimum",
        "exclusiveMaximum",
        "multipleOf",
        "minLength",
        "maxLength",
        "maxItems",
        "uniqueItems",
    ];
    match schema {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            let mut moved = serde_json::Map::new();
            for (k, v) in map {
                match k.as_str() {
                    "$schema" => {}
                    k if BOUNDS.contains(&k) => {
                        moved.insert(k.to_string(), v.clone());
                    }
                    "format" if !v.as_str().is_some_and(|f| FORMATS.contains(&f)) => {
                        moved.insert(k.to_string(), v.clone());
                    }
                    "minItems" if v.as_u64().is_some_and(|n| n > 1) => {
                        moved.insert(k.to_string(), v.clone());
                    }
                    // Maps of subschemas, keyed by name, not keywords.
                    "properties" | "$defs" | "definitions" => {
                        let inner = v
                            .as_object()
                            .map(|m| {
                                m.iter()
                                    .map(|(name, s)| (name.clone(), output_schema(s)))
                                    .collect()
                            })
                            .unwrap_or_default();
                        out.insert(k.to_string(), Value::Object(inner));
                    }
                    _ => {
                        out.insert(k.to_string(), output_schema(v));
                    }
                }
            }
            let is_object = out.contains_key("properties")
                || out.get("type").is_some_and(|t| {
                    t == "object"
                        || t.as_array()
                            .is_some_and(|a| a.iter().any(|t| t == "object"))
                });
            if is_object {
                out.insert("additionalProperties".into(), Value::Bool(false));
            }
            if !moved.is_empty() {
                let note = Value::Object(moved).to_string();
                let description = match out.get("description").and_then(Value::as_str) {
                    Some(d) => format!("{d} {note}"),
                    None => note,
                };
                out.insert("description".into(), json!(description));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(output_schema).collect()),
        other => other.clone(),
    }
}

/// The refusal in a response that stopped with `stop_reason: "refusal"`.
fn refusal(val: &Value) -> Option<Error> {
    (val["stop_reason"] == "refusal").then(|| {
        let details = &val["stop_details"];
        let reason = details["explanation"]
            .as_str()
            .or_else(|| details["category"].as_str())
            .unwrap_or("declined by the model's safeguards");
        Error::Refused(reason.to_string())
    })
}

/// Whether a response stopped short: at `max_tokens`, or with the context
/// window full. A tool call or JSON in it may be half made.
fn cut_off(val: &Value) -> bool {
    matches!(
        val["stop_reason"].as_str(),
        Some("max_tokens" | "model_context_window_exceeded")
    )
}

/// An `error` event in a stream that had begun: the status it would have
/// been answered with.
fn stream_error(event: &Value) -> Error {
    Error::Api {
        status: match event["error"]["type"].as_str() {
            Some("overloaded_error") => 529,
            Some("rate_limit_error") => 429,
            _ => 500,
        },
        message: event["error"]["message"]
            .as_str()
            .unwrap_or("the stream failed")
            .to_string(),
    }
}

/// A stream that closed before the message in it was over.
fn ended_early() -> Error {
    Error::Decode("the stream ended before its message did".into())
}

/// Run a request against the Anthropic Messages API, driving the tool loop.
pub(crate) async fn run(ai: &Ai, req: TextRequest, tools: &[Box<dyn Tool>]) -> Result<Response> {
    let url = format!("{}/v1/messages", ai.base_url(req.provider));

    let (system, mut messages) = initial_messages(&req)?;

    // Programmatic tool calling: a tool code may call says so, when the code
    // execution tool is there.
    let code = req
        .provider_tools
        .iter()
        .any(|pt| matches!(pt, ProviderTool::CodeExecution));
    let mut tool_specs: Vec<Value> = tools
        .iter()
        .map(|t| {
            let mut spec =
                json!({"name": t.name(), "description": t.description(), "input_schema": t.parameters()});
            if code && t.callable_from_code() {
                spec["allowed_callers"] = json!(["direct", CODE_EXECUTION]);
            }
            spec
        })
        .collect();
    // Native provider tools (web search / fetch) run server-side.
    let mut beta: Option<&'static str> = None;
    for pt in &req.provider_tools {
        tool_specs.push(pt.anthropic_spec(&req.model));
        if let Some(b) = pt.anthropic_beta(&req.model) {
            beta = Some(b);
        }
    }

    let mut usage = Usage::default();
    let mut steps = 0u32;
    // The code execution container, kept from response to request so code
    // paused for a tool call resumes; and the calls code has made.
    let mut container: Option<String> = None;
    let mut code_calls = 0u32;
    let mut runs = std::collections::HashSet::new();
    loop {
        let mut body = base_body(&req, &system, &messages, &tool_specs);
        if let Some(id) = &container {
            body["container"] = json!(id);
        }
        // Structured output: the final text is JSON matching the schema.
        // Forcing a tool call instead is refused by the newest models.
        if let Some(f) = &req.force {
            body["output_config"] =
                json!({"format": {"type": "json_schema", "schema": output_schema(&f.schema)}});
        }
        // `on_text`: each step streamed, its text told as it comes.
        if req.on_text.is_some() {
            body["stream"] = json!(true);
        }

        // Asked each step: a bearer token may be renewed mid-run.
        let auth = ai.auth(req.provider)?;
        // Asked for, so a gateway (Laravel) answers its own errors in JSON
        // too rather than redirecting to a login page.
        let mut builder = auth
            .apply(ai.http.post(&url))
            .header("accept", "application/json")
            .header("anthropic-version", VERSION);
        if let Some(b) = beta {
            builder = builder.header("anthropic-beta", b);
        }
        let resp = ai.send(builder.json(&body)).await?;
        let status = resp.status();
        let streamed = req.on_text.is_some()
            && status.is_success()
            && resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|t| t.starts_with("text/event-stream"));
        let val: Value = match (&req.on_text, streamed) {
            (Some(on_text), true) => read_stream(resp.bytes_stream(), steps, on_text).await?,
            _ => resp
                .json()
                .await
                .map_err(|e| Error::Decode(e.to_string()))?,
        };
        // Asked to stream and answered whole (a gateway that doesn't): the
        // step's text, told at once.
        if let (Some(on_text), false, true) = (&req.on_text, streamed, status.is_success()) {
            let text: String = val["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect();
            if !text.is_empty() {
                on_text(steps, &text);
            }
        }
        if !status.is_success() {
            let message = val["error"]["message"]
                .as_str()
                .unwrap_or("unknown error")
                .to_string();
            return Err(Error::Api {
                status: status.as_u16(),
                message,
            });
        }
        if let Some(u) = val.get("usage") {
            usage.add(usage_of(u));
        }

        if let Some(refused) = refusal(&val) {
            return Err(refused);
        }
        // Structured output that never matched its schema (Claude 5.6): the
        // response is to be discarded, its tool calls with it.
        if val["stop_reason"] == "schema_enforcement_failed" {
            return Err(Error::Decode(
                "the model's answer doesn't match the schema; asking again can succeed".into(),
            ));
        }
        let cut = cut_off(&val);

        let content = val["content"].as_array().cloned().unwrap_or_default();
        if let Some(id) = val["container"]["id"].as_str() {
            container = Some(id.to_owned());
        }
        if let Some(on_code) = &req.on_code {
            for event in code_events(&content, &mut runs) {
                on_code(event);
            }
        }

        // The server's own tool loop (web search / fetch) paused: send the
        // turn back as it is and the server resumes it. No "continue" message.
        if val["stop_reason"] == "pause_turn" {
            if steps >= req.max_steps {
                return Err(Error::MaxSteps(req.max_steps));
            }
            messages.push(json!({"role": "assistant", "content": content}));
            steps += 1;
            continue;
        }

        let tool_uses: Vec<&Value> = content.iter().filter(|b| b["type"] == "tool_use").collect();
        if tool_uses.is_empty() {
            let (text, citations) = answer(&content);
            if cut && (text.is_empty() || req.force.is_some()) {
                return Err(Error::CutOff);
            }
            if text.is_empty() {
                return Err(Error::Empty);
            }
            return Ok(Response::new(text, usage, steps).citing(citations).cut(cut));
        }
        // Half a call's input can still be valid JSON (a filter missing), so
        // none of a cut-off turn's tools run.
        if cut {
            return Err(Error::CutOff);
        }

        // Calls from code only: the code resumes, the model isn't asked
        // again, so it isn't a step. A prompt makes at most so many.
        let from_code = tool_uses.iter().all(|tu| called_from_code(tu));
        if from_code {
            code_calls += tool_uses.len() as u32;
            if code_calls > MAX_CODE_CALLS {
                return Err(Error::Unsupported(format!(
                    "code made more than {MAX_CODE_CALLS} tool calls in one prompt"
                )));
            }
        } else if steps >= req.max_steps {
            return Err(Error::MaxSteps(req.max_steps));
        }
        messages.push(json!({"role": "assistant", "content": content}));
        let mut results: Vec<Value> = Vec::new();
        for tu in tool_uses {
            let name = tu["name"].as_str().unwrap_or_default().to_string();
            let id = tu["id"].as_str().unwrap_or_default().to_string();
            // `allowed_callers` guides the model; it doesn't stop it.
            let refused = called_from_code(tu)
                && tools
                    .iter()
                    .any(|t| t.name() == name && !t.callable_from_code());
            let (output, failed) = if refused {
                let why = format!(
                    "error: `{name}` can't be called from code: call it directly, so the user can confirm it"
                );
                (why, true)
            } else {
                run_call(tools, &name, Ok(tu["input"].clone())).await
            };
            let mut result = json!({"type": "tool_result", "tool_use_id": id, "content": output});
            if failed {
                result["is_error"] = json!(true);
            }
            results.push(result);
        }
        // Only `tool_result` blocks: what a paused code run takes, and a
        // direct call too.
        messages.push(json!({"role": "user", "content": results}));
        if !from_code {
            steps += 1;
        }
    }
}

/// An answer's text blocks joined, and the web search results they cite
/// (RFC 0051): each block's citations back the block's part of the text.
/// Citations of other kinds (documents, fetched pages) aren't read.
fn answer(content: &[Value]) -> (String, Vec<Citation>) {
    let mut text = String::new();
    let mut citations = Vec::new();
    for block in content.iter().filter(|b| b["type"] == "text") {
        let start = text.len();
        text.push_str(block["text"].as_str().unwrap_or_default());
        let span = start..text.len();
        for c in block["citations"].as_array().into_iter().flatten() {
            let Some(url) = c["url"].as_str() else {
                continue;
            };
            if c["type"] != "web_search_result_location" || span.is_empty() {
                continue;
            }
            citations.push(Citation {
                url: url.to_owned(),
                title: c["title"].as_str().map(str::to_owned),
                cited_text: c["cited_text"].as_str().map(str::to_owned),
                span: span.clone(),
            });
        }
    }
    (text, citations)
}

/// At most this many tool calls from code in one prompt.
const MAX_CODE_CALLS: u32 = 500;

/// Whether `tool_use` was made by code in the code execution sandbox.
fn called_from_code(tool_use: &Value) -> bool {
    tool_use["caller"]["type"]
        .as_str()
        .is_some_and(|t| t.starts_with("code_execution"))
}

/// The code runs a response starts and ends, each run told once.
fn code_events(
    content: &[Value],
    seen: &mut std::collections::HashSet<String>,
) -> Vec<crate::stream::CodeEvent> {
    use crate::stream::CodeEvent;
    let mut events = Vec::new();
    for block in content {
        let id = block["id"]
            .as_str()
            .or_else(|| block["tool_use_id"].as_str())
            .unwrap_or_default()
            .to_owned();
        match block["type"].as_str() {
            Some("server_tool_use")
                if block["name"] == "code_execution" && seen.insert(format!("start:{id}")) =>
            {
                let code = block["input"]["code"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                events.push(CodeEvent::Started { id, code });
            }
            Some("code_execution_tool_result") if seen.insert(format!("end:{id}")) => {
                let result = &block["content"];
                events.push(CodeEvent::Finished {
                    id,
                    ok: result["return_code"].as_i64() == Some(0)
                        && result["type"] == "code_execution_result",
                    stdout: result["stdout"].as_str().unwrap_or_default().to_owned(),
                    stderr: result["stderr"]
                        .as_str()
                        .or_else(|| result["error_code"].as_str())
                        .unwrap_or_default()
                        .to_owned(),
                });
            }
            _ => {}
        }
    }
    events
}

/// A step's SSE, read into the message a whole answer would have been:
/// `content` (text, tool uses with their input, server tool blocks),
/// `stop_reason`, `stop_details` and `usage`. Each text delta is told to
/// `on_text` as it comes, with `step`.
pub(crate) async fn read_stream<S, B, E>(mut bytes: S, step: u32, on_text: &OnText) -> Result<Value>
where
    S: futures_util::Stream<Item = std::result::Result<B, E>> + Unpin,
    B: AsRef<[u8]>,
    E: Into<Error>,
{
    let mut message = json!({ "content": [], "usage": { "input_tokens": 0, "output_tokens": 0 } });
    let mut blocks: Vec<Value> = Vec::new();
    // Each tool use's input, as its JSON comes in pieces, by block.
    let mut inputs: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let mut lines = DataLines::default();
    let mut stopped = false;
    while let Some(chunk) = bytes.next().await {
        lines.push(chunk.map_err(Into::into)?.as_ref());
        while let Some(data) = lines.next() {
            let Ok(event) = serde_json::from_str::<Value>(&data) else {
                continue;
            };
            let index = event["index"].as_u64().unwrap_or(0) as usize;
            match event["type"].as_str() {
                Some("message_start") => {
                    for key in [
                        "input_tokens",
                        "cache_read_input_tokens",
                        "cache_creation_input_tokens",
                    ] {
                        if let Some(n) = event["message"]["usage"][key].as_u64() {
                            message["usage"][key] = json!(n);
                        }
                    }
                    // Code execution's container, as a whole answer has it.
                    if !event["message"]["container"].is_null() {
                        message["container"] = event["message"]["container"].clone();
                    }
                }
                Some("content_block_start") => {
                    if blocks.len() <= index {
                        blocks.resize(index + 1, Value::Null);
                    }
                    blocks[index] = event["content_block"].clone();
                }
                Some("content_block_delta") => {
                    let Some(block) = blocks.get_mut(index) else {
                        continue;
                    };
                    let delta = &event["delta"];
                    match delta["type"].as_str() {
                        Some("text_delta") => {
                            let piece = delta["text"].as_str().unwrap_or_default();
                            let text =
                                format!("{}{piece}", block["text"].as_str().unwrap_or_default());
                            block["text"] = json!(text);
                            if !piece.is_empty() {
                                on_text(step, piece);
                            }
                        }
                        Some("input_json_delta") => {
                            inputs
                                .entry(index)
                                .or_default()
                                .push_str(delta["partial_json"].as_str().unwrap_or_default());
                        }
                        Some("thinking_delta") => {
                            let text = format!(
                                "{}{}",
                                block["thinking"].as_str().unwrap_or_default(),
                                delta["thinking"].as_str().unwrap_or_default()
                            );
                            block["thinking"] = json!(text);
                        }
                        Some("signature_delta") => block["signature"] = delta["signature"].clone(),
                        Some("citations_delta") => {
                            if !block["citations"].is_array() {
                                block["citations"] = json!([]);
                            }
                            if let Some(list) = block["citations"].as_array_mut() {
                                list.push(delta["citation"].clone());
                            }
                        }
                        _ => {}
                    }
                }
                Some("content_block_stop") => {
                    if let (Some(block), Some(input)) =
                        (blocks.get_mut(index), inputs.remove(&index))
                    {
                        block["input"] = if input.trim().is_empty() {
                            json!({})
                        } else {
                            serde_json::from_str(&input)
                                .map_err(|e| Error::Decode(format!("a tool's input: {e}")))?
                        };
                    }
                }
                Some("message_delta") => {
                    for key in ["stop_reason", "stop_details", "container"] {
                        if !event["delta"][key].is_null() {
                            message[key] = event["delta"][key].clone();
                        }
                    }
                    if let Some(out) = event["usage"]["output_tokens"].as_u64() {
                        message["usage"]["output_tokens"] = json!(out);
                    }
                }
                Some("message_stop") => stopped = true,
                Some("error") => return Err(stream_error(&event)),
                _ => {}
            }
        }
    }
    if !stopped {
        return Err(ended_early());
    }
    blocks.retain(|b| !b.is_null());
    message["content"] = Value::Array(blocks);
    Ok(message)
}

/// Stream a plain-text response (no tools) via SSE: each piece to `tx`, and
/// in the end what it used and whether it was cut off.
pub(crate) async fn stream(
    ai: &Ai,
    req: TextRequest,
    tx: &UnboundedSender<Result<StreamChunk>>,
) -> Result<(Usage, bool)> {
    let auth = ai.auth(req.provider)?;
    let url = format!("{}/v1/messages", ai.base_url(req.provider));
    let (system, messages) = initial_messages(&req)?;

    let mut body = base_body(&req, &system, &messages, &[]);
    body["stream"] = json!(true);

    let request = auth
        .apply(ai.http.post(&url))
        .header("accept", "application/json")
        .header("anthropic-version", VERSION)
        .json(&body);
    let resp = ai.send(request).await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(Error::Api {
            status: status.as_u16(),
            message: error_message(&resp.text().await.unwrap_or_default()),
        });
    }

    let mut usage = Usage::default();
    let mut cut = false;
    let mut bytes = resp.bytes_stream();
    let mut lines = DataLines::default();
    while let Some(chunk) = bytes.next().await {
        lines.push(&chunk?);
        while let Some(data) = lines.next() {
            let Ok(event) = serde_json::from_str::<Value>(&data) else {
                continue;
            };
            match event["type"].as_str() {
                Some("content_block_delta") => {
                    if let Some(t) = event["delta"]["text"].as_str() {
                        if tx.send(Ok(StreamChunk::Delta(t.to_string()))).is_err() {
                            // Nobody reads it any more.
                            return Ok((usage, cut));
                        }
                    }
                }
                Some("message_start") => {
                    usage = Usage {
                        output_tokens: 0,
                        ..usage_of(&event["message"]["usage"])
                    };
                }
                Some("message_delta") => {
                    // A running total, not an increment.
                    if let Some(out) = event["usage"]["output_tokens"].as_u64() {
                        usage.output_tokens = out as u32;
                    }
                    if let Some(refused) = refusal(&event["delta"]) {
                        return Err(refused);
                    }
                    cut |= cut_off(&event["delta"]);
                }
                Some("message_stop") => return Ok((usage, cut)),
                Some("error") => return Err(stream_error(&event)),
                _ => {}
            }
        }
    }
    Err(ended_early())
}

#[cfg(test)]
mod tests {

    /// `sse` (a step's events) read as the network might hand it over: in
    /// pieces of `size` bytes, lines split anywhere.
    fn read(sse: &str, size: usize) -> (Result<Value>, Vec<(u32, String)>) {
        let told = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
        let seen = told.clone();
        let on_text: OnText = std::sync::Arc::new(move |step, piece: &str| {
            seen.lock().push((step, piece.to_owned()));
        });
        let pieces: Vec<std::result::Result<Vec<u8>, Error>> = sse
            .as_bytes()
            .chunks(size)
            .map(|c| Ok(c.to_vec()))
            .collect();
        let out =
            futures_executor_block(read_stream(futures_util::stream::iter(pieces), 2, &on_text));
        let told = told.lock().clone();
        (out, told)
    }

    fn futures_executor_block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(f)
    }

    fn events(list: &[Value]) -> String {
        list.iter()
            .map(|e| format!("event: {}\ndata: {}\n\n", e["type"].as_str().unwrap(), e))
            .collect()
    }

    #[test]
    fn a_streamed_answer_is_told_as_it_comes_and_read_whole() {
        let sse = events(&[
            json!({ "type": "message_start", "message": { "usage": { "input_tokens": 12, "output_tokens": 1 } } }),
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
            json!({ "type": "ping" }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Three invoices" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": " are overdue: æøå." } }),
            json!({ "type": "content_block_stop", "index": 0 }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": { "output_tokens": 9 } }),
            json!({ "type": "message_stop" }),
        ]);
        for size in [1, 7, 4096] {
            let (val, told) = read(&sse, size);
            let val = val.unwrap();
            assert_eq!(
                val["content"],
                json!([{ "type": "text", "text": "Three invoices are overdue: æøå." }])
            );
            assert_eq!(val["stop_reason"], "end_turn");
            assert_eq!(
                val["usage"],
                json!({ "input_tokens": 12, "output_tokens": 9 })
            );
            assert_eq!(
                told,
                [
                    (2, "Three invoices".to_owned()),
                    (2, " are overdue: æøå.".to_owned())
                ],
                "in pieces of {size}"
            );
        }
    }

    #[test]
    fn a_tool_use_is_read_from_its_pieces_after_the_text_before_it() {
        let sse = events(&[
            json!({ "type": "message_start", "message": { "usage": { "input_tokens": 30 } } }),
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Let me look." } }),
            json!({ "type": "content_block_stop", "index": 0 }),
            json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use", "id": "toolu_1", "name": "invoices_index", "input": {} } }),
            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": "{\"query\": {\"st" } }),
            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": "atus\": \"overdue\"}}" } }),
            json!({ "type": "content_block_stop", "index": 1 }),
            json!({ "type": "content_block_start", "index": 2, "content_block": { "type": "tool_use", "id": "toolu_2", "name": "ping", "input": {} } }),
            json!({ "type": "content_block_stop", "index": 2 }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" }, "usage": { "output_tokens": 40 } }),
            json!({ "type": "message_stop" }),
        ]);
        let (val, told) = read(&sse, 5);
        let val = val.unwrap();
        assert_eq!(
            val["content"],
            json!([
                { "type": "text", "text": "Let me look." },
                { "type": "tool_use", "id": "toolu_1", "name": "invoices_index", "input": { "query": { "status": "overdue" } } },
                { "type": "tool_use", "id": "toolu_2", "name": "ping", "input": {} },
            ])
        );
        assert_eq!(val["stop_reason"], "tool_use");
        assert_eq!(told, [(2, "Let me look.".to_owned())]);
    }

    #[test]
    fn a_refusal_an_error_and_a_cut_off_stream_are_said() {
        let refused = events(&[
            json!({ "type": "message_start", "message": { "usage": { "input_tokens": 3 } } }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "refusal", "stop_details": { "explanation": "no" } }, "usage": { "output_tokens": 1 } }),
            json!({ "type": "message_stop" }),
        ]);
        let val = read(&refused, 64).0.unwrap();
        assert!(matches!(refusal(&val), Some(Error::Refused(why)) if why == "no"));

        let overloaded = events(&[
            json!({ "type": "message_start", "message": { "usage": { "input_tokens": 3 } } }),
            json!({ "type": "error", "error": { "type": "overloaded_error", "message": "Overloaded" } }),
        ]);
        assert!(matches!(
            read(&overloaded, 64).0,
            Err(Error::Api { status: 529, .. })
        ));
        let other = events(&[
            json!({ "type": "error", "error": { "type": "api_error", "message": "boom" } }),
        ]);
        assert!(
            matches!(read(&other, 64).0, Err(Error::Api { status: 500, ref message }) if message == "boom")
        );

        let cut = events(&[
            json!({ "type": "message_start", "message": { "usage": { "input_tokens": 3 } } }),
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Hal" } }),
        ]);
        assert!(matches!(read(&cut, 64).0, Err(Error::Decode(_))));
        let bad_input = events(&[
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "tool_use", "id": "t", "name": "x", "input": {} } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "input_json_delta", "partial_json": "{\"a\": " } }),
            json!({ "type": "content_block_stop", "index": 0 }),
        ]);
        assert!(matches!(read(&bad_input, 64).0, Err(Error::Decode(_))));
    }

    use super::*;

    #[allow(dead_code)]
    #[derive(schemars::JsonSchema)]
    struct Order {
        /// Who ordered.
        customer: Customer,
        quantity: u32,
        note: Option<String>,
        lines: Vec<String>,
        placed: Placed,
    }

    #[allow(dead_code)]
    #[derive(schemars::JsonSchema)]
    struct Customer {
        email: String,
    }

    #[allow(dead_code)]
    #[derive(schemars::JsonSchema)]
    enum Placed {
        Web,
        Phone,
    }

    #[test]
    fn a_schemars_schema_becomes_one_structured_outputs_accept() {
        let schema = output_schema(&serde_json::to_value(schemars::schema_for!(Order)).unwrap());
        assert!(schema.get("$schema").is_none());
        assert_eq!(schema["additionalProperties"], false);
        // The nested struct lives in $defs and is closed too.
        let customer = &schema["$defs"]["Customer"];
        assert_eq!(customer["additionalProperties"], false);
        assert_eq!(customer["properties"]["email"]["type"], "string");
        // schemars bounds a u32 with `minimum` and an unknown `format`; both
        // move to the description, where the model still reads them.
        let quantity = &schema["properties"]["quantity"];
        assert!(quantity.get("minimum").is_none());
        assert!(quantity.get("format").is_none());
        let description = quantity["description"].as_str().unwrap();
        assert!(description.contains("\"minimum\":0"), "{description}");
        assert!(description.contains("uint32"), "{description}");
        // Property names that look like keywords stay properties.
        assert!(schema["properties"]["note"].is_object());
        assert_eq!(
            schema["required"],
            json!(["customer", "quantity", "lines", "placed"])
        );
    }

    #[test]
    fn supported_formats_and_small_min_items_stay() {
        let schema = output_schema(&json!({
            "type": "object",
            "description": "A meeting.",
            "properties": {
                "at": {"type": "string", "format": "date-time"},
                "guests": {"type": "array", "items": {"type": "string"}, "minItems": 1},
                "rooms": {"type": "array", "items": {"type": "string"}, "minItems": 2, "maxItems": 4},
                "code": {"type": "string", "description": "Room code.", "maxLength": 6},
                // A property named like a keyword is still a property.
                "format": {"type": "string"},
            },
            "$defs": {"uniqueItems": {"type": "object", "properties": {}}},
        }));
        assert_eq!(schema["properties"]["format"], json!({"type": "string"}));
        assert_eq!(schema["description"], "A meeting.");
        assert_eq!(schema["properties"]["at"]["format"], "date-time");
        assert_eq!(schema["properties"]["guests"]["minItems"], 1);
        let rooms = &schema["properties"]["rooms"];
        assert!(rooms.get("minItems").is_none() && rooms.get("maxItems").is_none());
        assert_eq!(rooms["description"], r#"{"maxItems":4,"minItems":2}"#);
        assert_eq!(
            schema["properties"]["code"]["description"],
            r#"Room code. {"maxLength":6}"#
        );
        // So is a definition.
        assert_eq!(schema["$defs"]["uniqueItems"]["type"], "object");
    }

    #[test]
    fn a_refusal_carries_its_explanation() {
        let refused = refusal(&json!({
            "stop_reason": "refusal",
            "stop_details": {"type": "refusal", "category": "cyber", "explanation": "Not this."},
        }));
        assert!(matches!(refused, Some(Error::Refused(r)) if r == "Not this."));
        let refused =
            refusal(&json!({"stop_reason": "refusal", "stop_details": {"category": "bio"}}));
        assert!(matches!(refused, Some(Error::Refused(r)) if r == "bio"));
        assert!(refusal(&json!({"stop_reason": "end_turn"})).is_none());
    }
}
