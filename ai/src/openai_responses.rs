//! OpenAI's Responses API (`POST /v1/responses`), for a chat with web search
//! (RFC 0049). Every other OpenAI chat stays on Chat Completions
//! ([`crate::openai`]).

use serde_json::{json, Value};

use crate::{
    attachment::{Content, Data},
    client::Ai,
    error::{Error, Result},
    message::Message,
    openai::{document, error_message},
    provider_tool::ProviderTool,
    request::TextRequest,
    response::{Citation, Response, Usage},
    tool::{parse_arguments, run_call, Tool},
};

/// The provider tools as Responses API tools: web search, with what OpenAI
/// can honour. Web fetch and code execution are Anthropic's.
fn provider_tool_specs(tools: &[ProviderTool]) -> Result<Vec<Value>> {
    tools
        .iter()
        .map(|tool| match tool {
            ProviderTool::WebSearch(search) => search.openai_spec(),
            ProviderTool::WebFetch(_) => Err(Error::Unsupported(
                "web fetch requires the Anthropic provider (OpenAI has no tool that fetches a \
                 given URL)"
                    .into(),
            )),
            ProviderTool::CodeExecution => Err(Error::Unsupported(
                "code execution requires the Anthropic provider".into(),
            )),
        })
        .collect()
}

/// A message's content: its text, or with attachments a part for each and
/// then the text.
fn content_of(m: &Message) -> Result<Value> {
    if m.attachments.is_empty() {
        return Ok(json!(m.content));
    }
    let mut parts = Vec::new();
    for a in &m.attachments {
        match a.content()? {
            Content::Image(data) => {
                if let Some(name) = a.label().filter(|_| m.attachments.len() > 1) {
                    parts.push(json!({"type": "input_text", "text": format!("{name}:")}));
                }
                parts.push(json!({"type": "input_image", "image_url": data.url()}));
            }
            Content::Pdf(Data::Url(url)) => {
                parts.push(json!({"type": "input_file", "file_url": url}));
            }
            Content::Pdf(data) => parts.push(json!({
                "type": "input_file",
                "filename": a.label().unwrap_or("document.pdf"),
                "file_data": data.url(),
            })),
            Content::Text(text) => {
                parts.push(json!({"type": "input_text", "text": document(a.label(), text)}));
            }
        }
    }
    if !m.content.is_empty() {
        parts.push(json!({"type": "input_text", "text": m.content}));
    }
    Ok(Value::Array(parts))
}

/// Run a request with web search against the Responses API, driving the tool
/// loop: the app's `function_call`s run here, the search runs at OpenAI.
pub(crate) async fn run(ai: &Ai, req: TextRequest, tools: &[Box<dyn Tool>]) -> Result<Response> {
    let mut tool_specs = provider_tool_specs(&req.provider_tools)?;
    tool_specs.extend(tools.iter().map(|t| {
        json!({
            "type": "function",
            "name": t.name(),
            "description": t.description(),
            "parameters": t.parameters(),
        })
    }));
    let url = format!(
        "{}/v1/responses",
        ai.base_url(req.provider).trim_end_matches('/')
    );

    let mut input: Vec<Value> = req
        .messages
        .iter()
        .map(|m| Ok(json!({"role": m.role.as_str(), "content": content_of(m)?})))
        .collect::<Result<_>>()?;

    let mut usage = Usage::default();
    let mut steps = 0u32;
    loop {
        let mut body = json!({
            "model": req.model,
            "input": input,
            "tools": tool_specs,
            "max_output_tokens": req.max_tokens,
            // Nothing kept at OpenAI between steps: each request carries the
            // conversation, reasoning included.
            "store": false,
            "include": ["reasoning.encrypted_content"],
        });
        if let Some(system) = req.system.as_deref().filter(|s| !s.is_empty()) {
            body["instructions"] = json!(system);
        }
        if let Some(t) = req.temperature {
            body["temperature"] = json!(t);
        }
        if let Some(f) = &req.force {
            body["text"] = json!({"format": {
                "type": "json_schema", "name": f.name, "schema": f.schema, "strict": false,
            }});
        }

        let auth = ai.auth(req.provider)?;
        let resp = ai.send(auth.apply(ai.http.post(&url)).json(&body)).await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: error_message(&text),
            });
        }
        let val: Value = serde_json::from_str(&text).map_err(|e| Error::Decode(e.to_string()))?;
        if val["status"] == "failed" {
            return Err(Error::Api {
                status: status.as_u16(),
                message: val["error"]["message"]
                    .as_str()
                    .unwrap_or("the response failed")
                    .to_string(),
            });
        }
        if let Some(u) = val.get("usage") {
            let count = |n: &Value| n.as_u64().unwrap_or(0) as u32;
            usage.add(Usage {
                input_tokens: count(&u["input_tokens"]),
                output_tokens: count(&u["output_tokens"]),
                cache_read_tokens: count(&u["input_tokens_details"]["cached_tokens"]),
                cache_write_tokens: 0,
            });
        }

        // Stopped at the token limit (or by a filter): see `Error::CutOff`.
        let cut = val["status"] == "incomplete";
        let output = val["output"].as_array().cloned().unwrap_or_default();
        let calls: Vec<&Value> = output
            .iter()
            .filter(|item| item["type"] == "function_call")
            .collect();

        if calls.is_empty() {
            let mut answer = String::new();
            let mut citations = Vec::new();
            for item in output.iter().filter(|i| i["type"] == "message") {
                for part in item["content"].as_array().into_iter().flatten() {
                    match part["type"].as_str() {
                        Some("output_text") => {
                            let text = part["text"].as_str().unwrap_or("");
                            citations.extend(cited(text, &part["annotations"], answer.len()));
                            answer.push_str(text);
                        }
                        Some("refusal") => {
                            return Err(Error::Refused(
                                part["refusal"].as_str().unwrap_or("refused").to_string(),
                            ))
                        }
                        _ => {}
                    }
                }
            }
            if cut && (answer.is_empty() || req.force.is_some()) {
                return Err(Error::CutOff);
            }
            if answer.is_empty() {
                return Err(Error::Empty);
            }
            return Ok(Response::new(answer, usage, steps)
                .citing(citations)
                .cut(cut));
        }
        if cut {
            return Err(Error::CutOff);
        }

        if steps >= req.max_steps {
            return Err(Error::MaxSteps(req.max_steps));
        }
        // The answer so far goes back as it came (its searches, reasoning and
        // calls), then each call's output.
        let mut outputs = Vec::with_capacity(calls.len());
        for call in &calls {
            let name = call["name"].as_str().unwrap_or_default();
            let (result, _) = run_call(tools, name, parse_arguments(&call["arguments"])).await;
            outputs.push(json!({
                "type": "function_call_output",
                "call_id": call["call_id"],
                "output": result,
            }));
        }
        input.extend(output.iter().cloned());
        input.extend(outputs);
        steps += 1;
    }
}

/// A text part's `url_citation` annotations as citations (RFC 0051), their
/// spans moved by `offset`, where the part starts in the answer. OpenAI's
/// indices count characters; they're read as `char`s with an exclusive end,
/// clamped to the part, and one with nothing left between them is dropped.
fn cited(text: &str, annotations: &Value, offset: usize) -> Vec<Citation> {
    let byte = |index: &Value| {
        let chars = index.as_u64().unwrap_or(0) as usize;
        text.char_indices()
            .nth(chars)
            .map_or(text.len(), |(at, _)| at)
    };
    annotations
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["type"] == "url_citation")
        .filter_map(|a| {
            let url = a["url"].as_str()?;
            let (start, end) = (byte(&a["start_index"]), byte(&a["end_index"]));
            (start < end).then(|| Citation {
                url: url.to_owned(),
                title: a["title"].as_str().map(str::to_owned),
                cited_text: None,
                span: offset + start..offset + end,
            })
        })
        .collect()
}
