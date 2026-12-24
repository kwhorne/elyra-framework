use thiserror::Error;

/// Errors from the AI SDK.
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum Error {
    /// Transport/HTTP failure (connection, timeout, TLS).
    #[error("http error: {0}")]
    Http(String),
    /// The provider returned a non-success status with a message.
    #[error("api error {status}: {message}")]
    Api { status: u16, message: String },
    /// No API key configured for the given provider.
    #[error("missing API key for {0} (set its env var)")]
    MissingKey(&'static str),
    /// The provider is authenticated with a bearer token
    /// ([`AiBuilder::bearer`](crate::AiBuilder::bearer)), and there's none now.
    #[error("no token for {0}: not signed in")]
    NoToken(&'static str),
    /// A response body could not be decoded as expected.
    #[error("decode error: {0}")]
    Decode(String),
    /// The response contained no usable content.
    #[error("empty response from provider")]
    Empty,
    /// A tool invocation failed.
    #[error("tool `{0}` failed: {1}")]
    Tool(String, String),
    /// The agent exceeded its tool-use step budget.
    #[error("exceeded max steps ({0})")]
    MaxSteps(u32),
    /// A feature isn't supported for the chosen provider/endpoint.
    #[error("unsupported: {0}")]
    Unsupported(String),
    /// The model declined the request (Anthropic's `stop_reason: "refusal"`),
    /// with its explanation or category.
    #[error("refused: {0}")]
    Refused(String),
    /// The model stopped at its token limit before it had an answer to give:
    /// nothing written yet (thinking counts against the limit too), a tool
    /// call or a structured answer half made. Raise
    /// [`max_tokens`](crate::Chat::max_tokens), or send less. A text answer
    /// cut short is returned, with
    /// [`Response::cut_off`](crate::Response::cut_off) set.
    #[error("cut off at the token limit before it finished: raise max_tokens, or send less")]
    CutOff,
    /// An [`Attachment`](crate::Attachment) can't be sent: its file can't be
    /// read, is too large, or isn't something a model reads. Nothing was
    /// asked.
    #[error("can't attach {0}")]
    Attachment(String),
    /// Something a request needs isn't set: a model for a provider without a
    /// default, or the base URL of a [`Compatible`](crate::Provider::Compatible)
    /// endpoint (RFC 0048).
    #[error("not configured: {0}")]
    NotConfigured(String),
    /// The configured token budget has been exhausted.
    #[error("token budget exceeded")]
    Budget,
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error::Http(e.to_string())
    }
}

/// AI SDK result type.
pub type Result<T> = std::result::Result<T, Error>;
