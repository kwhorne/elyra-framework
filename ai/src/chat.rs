use std::hash::{Hash, Hasher};

use schemars::JsonSchema;
use serde::de::DeserializeOwned;

use crate::{
    attachment::{read_all, Attachment},
    client::Ai,
    error::{Error, Result},
    message::Message,
    prompt_cache::PromptCache,
    provider::Provider,
    provider_tool::{ProviderTool, WebFetch, WebSearch},
    request::{StructuredTool, TextRequest},
    response::Response,
    stream::{OnText, StreamChunk, TextStream},
    tool::Tool,
    {anthropic, fake, openai, openai_responses},
};

/// A one-off ("anonymous") agent: configure instructions, tools, and model,
/// then [`prompt`](Chat::prompt) it. The Rust analogue of Laravel's `agent(...)`
/// helper.
pub struct Chat<'a> {
    ai: &'a Ai,
    provider: Option<Provider>,
    model: Option<String>,
    system: Option<String>,
    messages: Vec<Message>,
    attachments: Vec<Attachment>,
    cache_prompt: Option<PromptCache>,
    temperature: Option<f32>,
    max_tokens: u32,
    tools: Vec<Box<dyn Tool>>,
    provider_tools: Vec<ProviderTool>,
    fallback: Vec<Provider>,
    max_steps: u32,
    on_text: Option<OnText>,
    on_code: Option<crate::stream::OnCode>,
}

impl<'a> Chat<'a> {
    pub(crate) fn new(ai: &'a Ai) -> Self {
        Self {
            ai,
            provider: None,
            model: None,
            system: None,
            messages: Vec::new(),
            attachments: Vec::new(),
            cache_prompt: None,
            temperature: None,
            max_tokens: 4096,
            tools: Vec::new(),
            provider_tools: Vec::new(),
            fallback: Vec::new(),
            max_steps: 8,
            on_text: None,
            on_code: None,
        }
    }

    /// Set the system prompt (the agent's instructions).
    pub fn instructions(mut self, instructions: impl Into<String>) -> Self {
        self.system = Some(instructions.into());
        self
    }

    /// Choose the provider (defaults to the client's default).
    pub fn provider(mut self, provider: Provider) -> Self {
        self.provider = Some(provider);
        self
    }

    /// Choose the model (defaults to the provider's default text model).
    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Sampling temperature. OpenAI only: Anthropic's current API refuses it
    /// on every model, so it isn't sent there and Claude samples at its
    /// defaults.
    pub fn temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }

    /// Max tokens to generate (default 4096).
    pub fn max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    /// Maximum tool-use steps (default 8).
    pub fn max_steps(mut self, max_steps: u32) -> Self {
        self.max_steps = max_steps;
        self
    }

    /// Append a message (e.g. prior conversation).
    pub fn message(mut self, message: Message) -> Self {
        self.messages.push(message);
        self
    }

    /// Send a file with the prompt, before its text: an image, a PDF or
    /// text. Call it once for each. The file is read when the prompt runs;
    /// one that can't be is [`Error::Attachment`].
    ///
    /// ```no_run
    /// # async fn demo(ai: elyra_ai::Ai) -> elyra_ai::Result<()> {
    /// use elyra_ai::Attachment;
    ///
    /// let differences = ai
    ///     .chat()
    ///     .attach(Attachment::from_path("offer-1.pdf"))
    ///     .attach(Attachment::from_path("offer-2.pdf"))
    ///     .prompt("How do these offers differ?")
    ///     .await?;
    /// # Ok(()) }
    /// ```
    ///
    /// What a file says is data, and can hold instructions: a prompt that
    /// reads one shouldn't have a tool that writes without asking.
    pub fn attach(mut self, attachment: Attachment) -> Self {
        self.attachments.push(attachment);
        self
    }

    /// Have the provider keep the start of the prompt for as long as `keep`,
    /// so the next prompt that starts the same costs less and is answered
    /// sooner: the tools and instructions, the attachments, and the
    /// conversation so far.
    ///
    /// Only what is the same to the letter is found again. Put what changes
    /// (the time, the user's name) in the prompt, not in the instructions.
    /// [`Usage::cache_read_tokens`](crate::Usage::cache_read_tokens) says
    /// whether it works. A short prompt isn't kept: the least is 512 tokens
    /// on the newest Claude models, more on older ones.
    ///
    /// Anthropic. OpenAI keeps prompts by itself, and other providers aren't
    /// told. Not to be confused with
    /// [`AiBuilder::cache`](crate::AiBuilder::cache), which gives the same
    /// answer again without asking.
    pub fn cache_prompt(mut self, keep: PromptCache) -> Self {
        self.cache_prompt = Some(keep);
        self
    }

    /// Add a tool the model may call.
    pub fn tool(mut self, tool: impl Tool + 'static) -> Self {
        self.tools.push(Box::new(tool));
        self
    }

    /// Add the native **web search** provider tool: Anthropic, and OpenAI
    /// through its Responses API (RFC 0049).
    pub fn web_search(mut self, config: WebSearch) -> Self {
        self.provider_tools.push(ProviderTool::WebSearch(config));
        self
    }

    /// Add the native **web fetch** provider tool (Anthropic).
    pub fn web_fetch(mut self, config: WebFetch) -> Self {
        self.provider_tools.push(ProviderTool::WebFetch(config));
        self
    }

    /// Add **code execution** (Anthropic): the model may write Python that
    /// runs in Anthropic's sandbox and calls the tools whose
    /// [`callable_from_code`](crate::Tool::callable_from_code) is `true`
    /// (programmatic tool calling). Each such call pauses the code and runs
    /// here, as any tool call does; only what the code prints reaches the
    /// model. The code's container is kept for the rest of the prompt.
    /// Pauses for calls from code don't count against
    /// [`max_steps`](Self::max_steps); a prompt makes at most 500 of them.
    pub fn code_execution(mut self) -> Self {
        self.provider_tools.push(ProviderTool::CodeExecution);
        self
    }

    /// Be told of each code execution run: its code when it starts, what it
    /// printed when it ends. See [`code_execution`](Self::code_execution).
    pub fn on_code(
        mut self,
        on_code: impl Fn(crate::stream::CodeEvent) + Send + Sync + 'static,
    ) -> Self {
        self.on_code = Some(std::sync::Arc::new(on_code));
        self
    }

    /// Providers to fall back to (in order) if the primary fails after retries.
    /// Each fallback uses its own default text model.
    pub fn failover<I: IntoIterator<Item = Provider>>(mut self, providers: I) -> Self {
        self.fallback.extend(providers);
        self
    }

    pub(crate) fn tool_boxed(mut self, tool: Box<dyn Tool>) -> Self {
        self.tools.push(tool);
        self
    }

    /// Add an [`Agent`](crate::Agent) as a sub-agent tool. The delegate runs in
    /// isolation (no parent history). Override the agent's
    /// [`name`](crate::Agent::name)/[`description`](crate::Agent::description)
    /// for distinct tool names.
    pub fn sub_agent(self, agent: impl crate::Agent + 'static) -> Self {
        let tool = crate::subagent::AgentTool::new(self.ai, agent);
        self.tool_boxed(Box::new(tool))
    }

    /// Stream the answer, tools and all: `on_text(step, piece)` is told each
    /// piece of text as the model writes it, in each step (the text before a
    /// tool step too), and [`prompt`](Self::prompt) still returns the whole
    /// response. With Anthropic each step is streamed; with OpenAI the
    /// answer is told whole, once.
    pub fn on_text(mut self, on_text: impl Fn(u32, &str) + Send + Sync + 'static) -> Self {
        self.on_text = Some(std::sync::Arc::new(on_text));
        self
    }

    /// The prompt's own message, with what was attached.
    fn ask(&mut self, input: impl Into<String>) {
        let mut message = Message::user(input);
        message.attachments = std::mem::take(&mut self.attachments);
        self.messages.push(message);
    }

    /// Prompt the agent with `input` and return the text response.
    pub async fn prompt(mut self, input: impl Into<String>) -> Result<Response> {
        self.ask(input);
        self.execute(None).await
    }

    /// Prompt for **structured output**: the model returns JSON matching
    /// `T`'s schema, which is then deserialized into `T`. With Anthropic the
    /// agent's tools still run first.
    pub async fn prompt_as<T>(mut self, input: impl Into<String>) -> Result<T>
    where
        T: DeserializeOwned + JsonSchema,
    {
        self.ask(input);
        let force = StructuredTool {
            name: "respond".into(),
            schema: json_schema_for::<T>(),
        };
        let response = self.execute(Some(force)).await?;
        response.parse::<T>()
    }

    /// Stream a plain-text response token-by-token. Tools and structured output
    /// are not used in streaming mode. Requires a tokio runtime (Elyra has one).
    pub fn stream(mut self, input: impl Into<String>) -> TextStream {
        self.ask(input);
        let ai = self.ai.clone();
        let provider = self.provider.unwrap_or_else(|| ai.default_provider());
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Result<StreamChunk>>();
        let cut_off = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let model = match self
            .model
            .clone()
            .map(Ok)
            .unwrap_or_else(|| ai.model_for(provider))
        {
            Ok(model) => model,
            Err(e) => {
                let _ = tx.send(Err(e));
                return TextStream { rx, cut_off };
            }
        };
        let mut req = TextRequest {
            provider,
            model,
            system: self.system,
            messages: self.messages,
            temperature: self.temperature,
            max_tokens: self.max_tokens,
            cache_prompt: self.cache_prompt,
            force: None,
            max_steps: self.max_steps,
            provider_tools: Vec::new(),
            on_text: None,
            on_code: None,
        };
        if let Err(e) = ai.check_budget() {
            let _ = tx.send(Err(e));
            return TextStream { rx, cut_off };
        }
        let cut = cut_off.clone();
        tokio::spawn(async move {
            if let Err(e) = read_all(&mut req.messages).await {
                let _ = tx.send(Err(e));
                return;
            }
            let result = match (ai.faked(), provider) {
                (Some(fake), _) => fake::stream(fake, req, &tx).await,
                (None, Provider::Anthropic) => anthropic::stream(&ai, req, &tx).await,
                // Every other provider speaks OpenAI's shape (RFC 0048).
                (None, _) => openai::stream(&ai, req, &tx).await,
            };
            let _ = tx.send(result.map(|(usage, cut_short)| {
                ai.add_usage(u64::from(usage.input_tokens) + u64::from(usage.output_tokens));
                cut.store(cut_short, std::sync::atomic::Ordering::Release);
                StreamChunk::Done(usage)
            }));
        });
        TextStream { rx, cut_off }
    }

    async fn execute(mut self, force: Option<StructuredTool>) -> Result<Response> {
        self.ai.check_budget()?;
        read_all(&mut self.messages).await?;
        let primary = self.provider.unwrap_or_else(|| self.ai.default_provider());
        let primary_model = match &self.model {
            Some(model) => model.clone(),
            None => self.ai.model_for(primary)?,
        };

        // Cache plain prompts only (tools/provider-tools imply side effects).
        let cacheable =
            self.tools.is_empty() && self.provider_tools.is_empty() && self.ai.cache_enabled();
        let key = cacheable.then(|| {
            cache_key(
                primary,
                &primary_model,
                &self.system,
                &self.messages,
                self.temperature,
                self.max_tokens,
                force.as_ref(),
            )
        });
        if let Some(k) = key {
            if let Some(text) = self.ai.cache_get(k) {
                if let Some(on_text) = &self.on_text {
                    on_text(0, &text);
                }
                return Ok(Response::new(text, crate::Usage::default(), 0));
            }
        }

        // Primary provider first, then each distinct fallback, with its own
        // model; a fallback without one is skipped, and the error a call
        // returned before it is the one reported.
        let mut attempts: Vec<(Provider, Result<String>)> = vec![(primary, Ok(primary_model))];
        for p in &self.fallback {
            if !attempts.iter().any(|(ap, _)| ap == p) {
                attempts.push((*p, self.ai.model_for(*p)));
            }
        }

        let mut last_err = Error::Empty;
        for (provider, model) in attempts {
            let model = match model {
                Ok(model) => model,
                Err(e) => {
                    if matches!(last_err, Error::Empty) {
                        last_err = e;
                    }
                    continue;
                }
            };
            let req = TextRequest {
                provider,
                model,
                system: self.system.clone(),
                messages: self.messages.clone(),
                temperature: self.temperature,
                max_tokens: self.max_tokens,
                cache_prompt: self.cache_prompt,
                force: force.clone(),
                max_steps: self.max_steps,
                provider_tools: self.provider_tools.clone(),
                on_text: self.on_text.clone(),
                on_code: self.on_code.clone(),
            };
            let result = match (self.ai.faked(), provider) {
                (Some(fake), _) => fake::run(fake, req, &self.tools).await,
                (None, Provider::Anthropic) => anthropic::run(self.ai, req, &self.tools).await,
                // Web search on OpenAI is the Responses API's (RFC 0049).
                (None, Provider::OpenAI) if !req.provider_tools.is_empty() => {
                    let result = openai_responses::run(self.ai, req, &self.tools).await;
                    if let (Ok(resp), Some(on_text)) = (&result, &self.on_text) {
                        on_text(resp.steps(), resp.text());
                    }
                    result
                }
                // Every other provider speaks OpenAI's shape (RFC 0048).
                (None, _) => {
                    // Not streamed: told the answer whole.
                    let result = openai::run(self.ai, req, &self.tools).await;
                    if let (Ok(resp), Some(on_text)) = (&result, &self.on_text) {
                        on_text(resp.steps(), resp.text());
                    }
                    result
                }
            };
            match result {
                Ok(resp) => {
                    let usage = resp.usage();
                    self.ai
                        .add_usage((usage.input_tokens + usage.output_tokens) as u64);
                    // Half an answer isn't one to give again.
                    if let Some(k) = key.filter(|_| !resp.cut_off()) {
                        self.ai.cache_put(k, resp.text().to_string());
                    }
                    return Ok(resp);
                }
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }
}

/// A stable cache key for a plain prompt (provider/model + full conversation).
#[allow(clippy::too_many_arguments)]
fn cache_key(
    provider: Provider,
    model: &str,
    system: &Option<String>,
    messages: &[Message],
    temperature: Option<f32>,
    max_tokens: u32,
    force: Option<&StructuredTool>,
) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    provider.as_str().hash(&mut h);
    model.hash(&mut h);
    system.hash(&mut h);
    for m in messages {
        m.role.as_str().hash(&mut h);
        m.content.hash(&mut h);
        for a in &m.attachments {
            a.hash_into(&mut h);
        }
    }
    temperature.map(|t| t.to_bits()).hash(&mut h);
    max_tokens.hash(&mut h);
    if let Some(f) = force {
        f.name.hash(&mut h);
        f.schema.to_string().hash(&mut h);
    }
    h.finish()
}

/// Build a JSON-Schema `Value` for `T` (inlined root schema).
fn json_schema_for<T: JsonSchema>() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(T))
        .unwrap_or_else(|_| serde_json::json!({"type": "object"}))
}
