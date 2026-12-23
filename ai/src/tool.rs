use async_trait::async_trait;

use serde_json::{json, Value};

use crate::error::Result;

/// A tool the model can call during a prompt.
///
/// Mirrors Laravel's `Tool` contract: a `name`, a `description`, a JSON-Schema
/// for the parameters, and a `call` that runs the tool and returns a string the
/// model reads back.
#[async_trait]
pub trait Tool: Send + Sync {
    /// The tool name the model uses to call it (snake_case recommended).
    fn name(&self) -> String;

    /// What the tool does — shown to the model.
    fn description(&self) -> String;

    /// JSON Schema (an `object` schema) describing the call arguments.
    fn parameters(&self) -> serde_json::Value;

    /// Run the tool with the model-provided `args`.
    async fn call(&self, args: serde_json::Value) -> Result<String>;

    /// Whether code the model runs in Anthropic's code execution sandbox may
    /// call this tool ([`Chat::code_execution`](crate::Chat::code_execution),
    /// programmatic tool calling). Off by default; a tool the user confirms
    /// one call at a time stays off. A call from code to a tool that says no
    /// is refused to the code, whatever the model sent.
    fn callable_from_code(&self) -> bool {
        false
    }
}

/// A call's arguments as the OpenAI-shaped APIs send them: JSON in a string,
/// or (some compatible endpoints) the object itself. None is no arguments.
/// JSON that doesn't parse is an error the model is told: run with nothing
/// in its place, a tool would do something else than it was asked.
pub(crate) fn parse_arguments(raw: &Value) -> std::result::Result<Value, String> {
    match raw {
        Value::Null => Ok(json!({})),
        Value::String(text) if text.trim().is_empty() => Ok(json!({})),
        Value::String(text) => serde_json::from_str(text)
            .map_err(|e| format!("the arguments aren't valid JSON ({e}); the tool didn't run")),
        other => Ok(other.clone()),
    }
}

/// Run the tool the model asked for: what it reads back, and whether the
/// call failed.
pub(crate) async fn run_call(
    tools: &[Box<dyn Tool>],
    name: &str,
    args: std::result::Result<Value, String>,
) -> (String, bool) {
    let result = match (tools.iter().find(|t| t.name() == name), args) {
        (Some(tool), Ok(args)) => tool.call(args).await.map_err(|e| e.to_string()),
        (Some(_), Err(why)) => Err(why),
        (None, _) => Err(format!("unknown tool `{name}`")),
    };
    match result {
        Ok(output) => (output, false),
        Err(why) => (format!("error: {why}"), true),
    }
}
