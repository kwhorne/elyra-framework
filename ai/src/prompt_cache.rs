use serde_json::{json, Value};

/// How long the provider keeps the start of a prompt, so the next one that
/// starts the same is cheaper and quicker to read. See
/// [`Chat::cache_prompt`](crate::Chat::cache_prompt).
///
/// Each use starts the time again. Writing costs more than reading a prompt
/// uncached (on Anthropic 1.25 times for five minutes, twice for an hour)
/// and reading it back a fraction, so it pays off from the second prompt on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PromptCache {
    /// Five minutes: prompts that follow each other, an agent's tool steps.
    FiveMinutes,
    /// An hour: a conversation whose user takes their time.
    OneHour,
}

impl PromptCache {
    /// The marker in Anthropic's requests.
    pub(crate) fn control(self) -> Value {
        match self {
            PromptCache::FiveMinutes => json!({"type": "ephemeral"}),
            PromptCache::OneHour => json!({"type": "ephemeral", "ttl": "1h"}),
        }
    }
}
