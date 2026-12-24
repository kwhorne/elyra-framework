use crate::{
    message::Message, prompt_cache::PromptCache, provider::Provider, provider_tool::ProviderTool,
    stream::OnText,
};

/// A structured-output request. Anthropic answers JSON matching the schema
/// (`output_config.format`); OpenAI is forced to call a synthetic tool whose
/// arguments are the JSON result (not executed).
#[derive(Clone)]
pub(crate) struct StructuredTool {
    pub name: String,
    pub schema: serde_json::Value,
}

/// A normalized text-generation request handed to a provider driver.
pub(crate) struct TextRequest {
    pub provider: Provider,
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<Message>,
    pub temperature: Option<f32>,
    pub max_tokens: u32,
    pub cache_prompt: Option<PromptCache>,
    pub force: Option<StructuredTool>,
    pub max_steps: u32,
    /// Native provider-executed tools (web search / fetch).
    pub provider_tools: Vec<ProviderTool>,
    /// `Chat::on_text`: stream each step, telling this its text as it comes.
    pub on_text: Option<OnText>,
    /// `Chat::on_code`: told of each code execution run.
    pub on_code: Option<crate::stream::OnCode>,
}
