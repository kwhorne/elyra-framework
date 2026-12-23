use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    client::Ai,
    error::{Error, Result},
    provider::Provider,
    request::TextRequest,
    response::{Response, Usage},
    sse::DataLines,
    stream::StreamChunk,
    tool::{parse_arguments, run_call, Tool},
};

/// The message in an error body: OpenAI's `{"error": {"message"}}`, the
/// same inside a list (as some compatible endpoints send it), a bare
/// `{"message"}` or `{"error": "…"}`, else the body itself, trimmed and
/// cut at 500 characters.
pub(crate) fn error_message(body: &str) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(body) {
        let one = if val.is_array() { &val[0] } else { &val };
        for found in [
            &one["error"]["message"],
            &one["message"],
            &one["error"],
            &one["detail"],
        ] {
            if let Some(text) = found.as_str().filter(|t| !t.is_empty()) {
                return text.to_string();
            }
        }
    }
    let body = body.trim();
    if body.is_empty() {
        return "no message".to_string();
    }
    body.chars().take(500).collect()
}

/// Build the OpenAI message list (system + user/assistant).
fn initial_messages(req: &TextRequest) -> Vec<Value> {
    let mut messages: Vec<Value> = Vec::new();
    if let Some(s) = &req.system {
        if !s.is_empty() {
            messages.push(json!({"role": "system", "content": s}));
        }
    }
    for m in &req.messages {
        messages.push(json!({"role": m.role.as_str(), "content": m.content}));
    }
    messages
}

/// What the token limit is called. OpenAI's newer models (the o-series,
/// GPT-5) refuse `max_tokens`, and all of its models take the new name; the
/// other providers' endpoints know the old one.
fn limit_key(provider: Provider) -> &'static str {
    match provider {
        Provider::OpenAI => "max_completion_tokens",
        _ => "max_tokens",
    }
}

/// Run a request against the OpenAI Chat Completions API, driving the tool loop.
pub(crate) async fn run(ai: &Ai, req: TextRequest, tools: &[Box<dyn Tool>]) -> Result<Response> {
    if !req.provider_tools.is_empty() {
        return Err(Error::Unsupported(format!(
            "provider tools on {}: web search runs on Anthropic and OpenAI, web fetch and code \
             execution on Anthropic",
            req.provider.as_str()
        )));
    }
    let url = ai.chat_url(req.provider)?;

    let mut messages = initial_messages(&req);

    let mut tool_specs: Vec<Value> = tools
        .iter()
        .map(|t| {
            json!({"type": "function", "function": {
                "name": t.name(), "description": t.description(), "parameters": t.parameters(),
            }})
        })
        .collect();
    if let Some(f) = &req.force {
        tool_specs.push(json!({"type": "function", "function": {
            "name": f.name, "description": "Return the final structured result.", "parameters": f.schema,
        }}));
    }

    let mut usage = Usage::default();
    let mut steps = 0u32;
    loop {
        let mut body = json!({"model": req.model, "messages": messages});
        body[limit_key(req.provider)] = json!(req.max_tokens);
        if let Some(t) = req.temperature {
            body["temperature"] = json!(t);
        }
        if !tool_specs.is_empty() {
            body["tools"] = json!(tool_specs);
        }
        if let Some(f) = &req.force {
            body["tool_choice"] = json!({"type": "function", "function": {"name": f.name}});
        }

        let auth = ai.auth(req.provider)?;
        let resp = ai.send(auth.apply(ai.http.post(&url)).json(&body)).await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: error_message(&body),
            });
        }
        let val: Value = serde_json::from_str(&body).map_err(|e| Error::Decode(e.to_string()))?;
        if let Some(u) = val.get("usage") {
            usage.input_tokens += u["prompt_tokens"].as_u64().unwrap_or(0) as u32;
            usage.output_tokens += u["completion_tokens"].as_u64().unwrap_or(0) as u32;
        }

        let msg = val["choices"][0]["message"].clone();
        let tool_calls = msg["tool_calls"].as_array().cloned().unwrap_or_default();
        if let Some(why) = msg["refusal"].as_str().filter(|w| !w.is_empty()) {
            return Err(Error::Refused(why.to_string()));
        }
        // Stopped at the token limit: a call's arguments may be half made,
        // so none runs, and half a structured answer isn't one.
        let cut = val["choices"][0]["finish_reason"] == "length";
        if cut && (req.force.is_some() || !tool_calls.is_empty()) {
            return Err(Error::CutOff);
        }

        if let Some(f) = &req.force {
            for tc in &tool_calls {
                if tc["function"]["name"] == f.name.as_str() {
                    let args = tc["function"]["arguments"].as_str().unwrap_or("{}");
                    return Ok(Response::new(args.to_string(), usage, steps));
                }
            }
            return Err(Error::Empty);
        }

        if tool_calls.is_empty() {
            let text = msg["content"].as_str().unwrap_or_default().to_string();
            if text.is_empty() {
                return Err(if cut { Error::CutOff } else { Error::Empty });
            }
            return Ok(Response::new(text, usage, steps).cut(cut));
        }

        if steps >= req.max_steps {
            return Err(Error::MaxSteps(req.max_steps));
        }
        messages.push(msg);
        for tc in &tool_calls {
            let name = tc["function"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let id = tc["id"].as_str().unwrap_or_default().to_string();
            let args = parse_arguments(&tc["function"]["arguments"]);
            let (output, _) = run_call(tools, &name, args).await;
            messages.push(json!({"role": "tool", "tool_call_id": id, "content": output}));
        }
        steps += 1;
    }
}

/// Stream a plain-text response (no tools) via SSE: each piece to `tx`, and
/// in the end what it used and whether it was cut off.
pub(crate) async fn stream(
    ai: &Ai,
    req: TextRequest,
    tx: &UnboundedSender<Result<StreamChunk>>,
) -> Result<(Usage, bool)> {
    let auth = ai.auth(req.provider)?;
    let url = ai.chat_url(req.provider)?;

    let mut body = json!({
        "model": req.model,
        "messages": initial_messages(&req),
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    body[limit_key(req.provider)] = json!(req.max_tokens);
    if let Some(t) = req.temperature {
        body["temperature"] = json!(t);
    }

    let resp = ai.send(auth.apply(ai.http.post(&url)).json(&body)).await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(Error::Api {
            status: status.as_u16(),
            message: error_message(&resp.text().await.unwrap_or_default()),
        });
    }

    let mut usage = Usage::default();
    let mut finish: Option<String> = None;
    let mut bytes = resp.bytes_stream();
    let mut lines = DataLines::default();
    let mut open = true;
    while open {
        match bytes.next().await {
            Some(chunk) => lines.push(&chunk?),
            None => {
                lines.end();
                open = false;
            }
        }
        while let Some(data) = lines.next() {
            let cut = finish.as_deref() == Some("length");
            if data == "[DONE]" {
                return Ok((usage, cut));
            }
            let Ok(val) = serde_json::from_str::<Value>(&data) else {
                continue;
            };
            if !val["error"].is_null() {
                return Err(Error::Api {
                    status: val["error"]["code"]
                        .as_u64()
                        .and_then(|c| u16::try_from(c).ok())
                        .unwrap_or(500),
                    message: error_message(&data),
                });
            }
            let choice = &val["choices"][0];
            if let Some(t) = choice["delta"]["content"].as_str() {
                if tx.send(Ok(StreamChunk::Delta(t.to_string()))).is_err() {
                    // Nobody reads it any more.
                    return Ok((usage, cut));
                }
            }
            if let Some(why) = choice["finish_reason"].as_str() {
                finish = Some(why.to_owned());
            }
            if let Some(u) = val.get("usage").filter(|u| !u.is_null()) {
                // The request's total; an endpoint that sends it with every
                // chunk sends a running one.
                usage.input_tokens = u["prompt_tokens"].as_u64().unwrap_or(0) as u32;
                usage.output_tokens = u["completion_tokens"].as_u64().unwrap_or(0) as u32;
            }
        }
    }
    // Some endpoints never send `[DONE]`: a finish reason is enough.
    match finish {
        Some(why) => Ok((usage, why == "length")),
        None => Err(Error::Decode(
            "the stream ended before its message did".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::error_message;

    #[test]
    fn an_error_body_says_what_went_wrong_whatever_its_shape() {
        let openai = r#"{"error": {"message": "bad key", "type": "auth"}}"#;
        assert_eq!(error_message(openai), "bad key");
        let listed = r#"[{"error": {"code": 400, "message": "model not found"}}]"#;
        assert_eq!(error_message(listed), "model not found");
        assert_eq!(error_message(r#"{"message": "slow down"}"#), "slow down");
        assert_eq!(
            error_message(r#"{"error": "no such model"}"#),
            "no such model"
        );
        assert_eq!(error_message("  Bad Gateway\n"), "Bad Gateway");
        assert_eq!(error_message(""), "no message");
        assert_eq!(error_message(&"x".repeat(900)).len(), 500);
    }
}
