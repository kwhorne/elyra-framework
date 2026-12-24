//! A scripted model for tests: no network, no key, and the real tool loop.

use std::collections::VecDeque;
use std::sync::Arc;

use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    anthropic::initial_messages,
    error::{Error, Result},
    prompt_cache::PromptCache,
    request::TextRequest,
    response::{Citation, Response, Usage},
    stream::StreamChunk,
    tool::{run_call, Tool},
};

/// A stand-in for the model, answering from a script, for tests.
///
/// Each prompt step takes the next reply: text ends the run, a tool call runs
/// the agent's real [`Tool`] and goes on with its result, as a provider
/// would. What was sent and what the tools answered are kept for asserting.
///
/// ```
/// use elyra_ai::{Ai, AiFake};
/// use serde_json::json;
///
/// let fake = AiFake::new()
///     .tool_call("lookup", json!({ "name": "Ada" }))
///     .text("Ada has two overdue invoices.");
/// let ai = Ai::fake(fake.clone());
/// // … prompt an agent with a `lookup` tool, then:
/// // assert_eq!(fake.calls()[0].output, "…");
/// # let _ = ai;
/// ```
///
/// A run that needs a reply the script doesn't have panics, naming the
/// step: a test that prompts more than it meant to fails loudly.
#[derive(Clone, Default)]
pub struct AiFake {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
struct Inner {
    replies: VecDeque<(Reply, Usage)>,
    requests: Vec<FakeRequest>,
    calls: Vec<FakeCall>,
    /// `pace`: how long each streamed piece takes.
    pace: Option<std::time::Duration>,
    /// `transcript`: what `transcribe` answers, in order.
    transcripts: VecDeque<std::result::Result<String, (u16, String)>>,
    transcriptions: Vec<FakeTranscription>,
}

enum Reply {
    /// The text, and the sources it cites (`text_citing`).
    Text(String, Vec<Citation>),
    /// The text before them (`tool_call_saying`), and the calls.
    ToolCalls(Option<String>, Vec<(String, Value)>),
    /// The text up to the token limit; empty when it had none yet.
    CutOff(String),
    Refusal(String),
    Error(u16, String),
}

/// One step's request, as the fake received it.
#[derive(Clone, Debug)]
pub struct FakeRequest {
    pub model: String,
    /// The instructions, with any system messages appended.
    pub system: String,
    /// The conversation so far, in the Messages API's shape: `user` and
    /// `assistant` turns, with `tool_use` and `tool_result` blocks. A
    /// message with attachments has an `image` or `document` block for each,
    /// then its text.
    pub messages: Vec<Value>,
    /// The names of the tools offered.
    pub tools: Vec<String>,
    /// Whether structured output was asked for.
    pub structured: bool,
    pub max_tokens: u32,
    /// What [`cache_prompt`](crate::Chat::cache_prompt) asked for.
    pub cache_prompt: Option<PromptCache>,
}

/// One `transcribe` request, as the fake received it.
#[derive(Clone, Debug, PartialEq)]
pub struct FakeTranscription {
    pub filename: String,
    /// The audio's size, in bytes.
    pub bytes: usize,
    pub model: String,
    pub language: Option<String>,
}

/// A tool the script called, and what it answered.
#[derive(Clone, Debug, PartialEq)]
pub struct FakeCall {
    pub name: String,
    pub input: Value,
    /// The tool's output, as the model would read it; `error: …` when it
    /// failed or doesn't exist.
    pub output: String,
}

impl AiFake {
    /// An empty script.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reply with `text`, ending the run. For structured output, the JSON.
    pub fn text(self, text: impl Into<String>) -> Self {
        self.push(Reply::Text(text.into(), Vec::new()))
    }

    /// Reply with `text` citing `citations`, as a web-search answer does
    /// ([`Response::citations`]).
    ///
    /// # Panics
    ///
    /// When a citation's span isn't a range of `text` on `char` boundaries,
    /// so a test with a wrong span fails where it's written.
    pub fn text_citing(
        self,
        text: impl Into<String>,
        citations: impl IntoIterator<Item = Citation>,
    ) -> Self {
        let text = text.into();
        let citations: Vec<Citation> = citations.into_iter().collect();
        for c in &citations {
            assert!(
                text.get(c.span.clone()).is_some(),
                "AiFake::text_citing: the span {:?} of {} isn't a range of the text ({} bytes) on char boundaries",
                c.span,
                c.url,
                text.len()
            );
        }
        self.push(Reply::Text(text, citations))
    }

    /// Reply with a call to the tool `name`.
    pub fn tool_call(self, name: impl Into<String>, input: Value) -> Self {
        self.push(Reply::ToolCalls(None, vec![(name.into(), input)]))
    }

    /// Say `text`, then call the tool `name` ("Let me look that up.").
    pub fn tool_call_saying(
        self,
        text: impl Into<String>,
        name: impl Into<String>,
        input: Value,
    ) -> Self {
        self.push(Reply::ToolCalls(
            Some(text.into()),
            vec![(name.into(), input)],
        ))
    }

    /// With [`on_text`](crate::Chat::on_text), take `pace` over each word
    /// streamed, so a test can act while an answer is being written.
    pub fn pace(self, pace: std::time::Duration) -> Self {
        self.inner.lock().pace = Some(pace);
        self
    }

    /// Reply with several tool calls in one turn, run in order.
    pub fn tool_calls<I, S>(self, calls: I) -> Self
    where
        I: IntoIterator<Item = (S, Value)>,
        S: Into<String>,
    {
        let calls = calls.into_iter().map(|(n, i)| (n.into(), i)).collect();
        self.push(Reply::ToolCalls(None, calls))
    }

    /// Stop at the token limit after `text`: a response whose
    /// [`cut_off`](crate::Response::cut_off) is `true`, or
    /// [`Error::CutOff`] when `text` is empty or a structured answer was
    /// asked for.
    pub fn cut_off(self, text: impl Into<String>) -> Self {
        self.push(Reply::CutOff(text.into()))
    }

    /// Decline, as the model's safeguards do: [`Error::Refused`].
    pub fn refusal(self, explanation: impl Into<String>) -> Self {
        self.push(Reply::Refusal(explanation.into()))
    }

    /// Fail with an API error: [`Error::Api`].
    pub fn error(self, status: u16, message: impl Into<String>) -> Self {
        self.push(Reply::Error(status, message.into()))
    }

    /// The token usage the last reply reports (default: none).
    pub fn usage(self, input_tokens: u32, output_tokens: u32) -> Self {
        if let Some((_, usage)) = self.inner.lock().replies.back_mut() {
            usage.input_tokens = input_tokens;
            usage.output_tokens = output_tokens;
        }
        self
    }

    /// How much of the last reply's prompt was read from the provider's
    /// prompt cache and written to it (default: none). Both are part of the
    /// input [`usage`](Self::usage) sets.
    pub fn cached(self, read_tokens: u32, write_tokens: u32) -> Self {
        if let Some((_, usage)) = self.inner.lock().replies.back_mut() {
            usage.cache_read_tokens = read_tokens;
            usage.cache_write_tokens = write_tokens;
        }
        self
    }

    /// Answer the next [`transcribe`](crate::Ai::transcribe) with `text`.
    /// Transcripts are a script of their own, apart from the replies.
    pub fn transcript(self, text: impl Into<String>) -> Self {
        self.inner.lock().transcripts.push_back(Ok(text.into()));
        self
    }

    /// Fail the next [`transcribe`](crate::Ai::transcribe) with an API error.
    pub fn transcript_error(self, status: u16, message: impl Into<String>) -> Self {
        self.inner
            .lock()
            .transcripts
            .push_back(Err((status, message.into())));
        self
    }

    /// Every `transcribe` request so far, in order.
    pub fn transcriptions(&self) -> Vec<FakeTranscription> {
        self.inner.lock().transcriptions.clone()
    }

    /// Every step's request so far, in order.
    pub fn requests(&self) -> Vec<FakeRequest> {
        self.inner.lock().requests.clone()
    }

    /// Every tool call so far, with its output.
    pub fn calls(&self) -> Vec<FakeCall> {
        self.inner.lock().calls.clone()
    }

    /// Whether every scripted reply and transcript was used.
    pub fn is_spent(&self) -> bool {
        let inner = self.inner.lock();
        inner.replies.is_empty() && inner.transcripts.is_empty()
    }

    /// Record `request` and take the transcript for it.
    pub(crate) fn transcribe(&self, request: FakeTranscription) -> Result<String> {
        let mut inner = self.inner.lock();
        let n = inner.transcriptions.len() + 1;
        inner.transcriptions.push(request);
        match inner.transcripts.pop_front() {
            Some(Ok(text)) => Ok(text),
            Some(Err((status, message))) => Err(Error::Api { status, message }),
            None => panic!(
                "AiFake: transcription {n} asked for a transcript, and the script has no more"
            ),
        }
    }

    fn push(self, reply: Reply) -> Self {
        self.inner
            .lock()
            .replies
            .push_back((reply, Usage::default()));
        self
    }

    /// Record `request` and take the reply to it.
    fn next(&self, request: FakeRequest) -> (Reply, Usage) {
        let mut inner = self.inner.lock();
        let step = inner.requests.len() + 1;
        inner.requests.push(request);
        inner.replies.pop_front().unwrap_or_else(|| {
            panic!("AiFake: step {step} asked for a reply, and the script has no more")
        })
    }
}

/// [`Chat::prompt`](crate::Chat::prompt) against the script.
pub(crate) async fn run(
    fake: &AiFake,
    req: TextRequest,
    tools: &[Box<dyn Tool>],
) -> Result<Response> {
    let (system, mut messages) = initial_messages(&req)?;
    let names: Vec<String> = tools.iter().map(|t| t.name()).collect();
    let mut usage = Usage::default();
    let mut steps = 0u32;
    loop {
        let (reply, used) = fake.next(FakeRequest {
            model: req.model.clone(),
            system: system.clone(),
            messages: messages.clone(),
            tools: names.clone(),
            structured: req.force.is_some(),
            max_tokens: req.max_tokens,
            cache_prompt: req.cache_prompt,
        });
        usage.add(used);
        let (said, calls) = match reply {
            Reply::Text(text, citations) => {
                tell(fake, &req, steps, &text).await;
                return Ok(Response::new(text, usage, steps).citing(citations));
            }
            Reply::CutOff(text) if text.is_empty() || req.force.is_some() => {
                return Err(Error::CutOff)
            }
            Reply::CutOff(text) => {
                tell(fake, &req, steps, &text).await;
                return Ok(Response::new(text, usage, steps).cut(true));
            }
            Reply::Refusal(why) => return Err(Error::Refused(why)),
            Reply::Error(status, message) => return Err(Error::Api { status, message }),
            Reply::ToolCalls(said, calls) => (said, calls),
        };
        if let Some(said) = &said {
            tell(fake, &req, steps, said).await;
        }
        if steps >= req.max_steps {
            return Err(Error::MaxSteps(req.max_steps));
        }
        let mut uses: Vec<Value> = said
            .iter()
            .map(|text| json!({ "type": "text", "text": text }))
            .collect();
        let mut results = Vec::new();
        for (n, (name, input)) in calls.into_iter().enumerate() {
            let id = format!("toolu_fake_{steps}_{n}");
            let (output, failed) = run_call(tools, &name, Ok(input.clone())).await;
            uses.push(json!({ "type": "tool_use", "id": id, "name": name, "input": input }));
            let mut result = json!({ "type": "tool_result", "tool_use_id": id, "content": output });
            if failed {
                result["is_error"] = json!(true);
            }
            results.push(result);
            fake.inner.lock().calls.push(FakeCall {
                name,
                input,
                output,
            });
        }
        messages.push(json!({ "role": "assistant", "content": uses }));
        messages.push(json!({ "role": "user", "content": results }));
        steps += 1;
    }
}

/// With `on_text`, tell it `text` a word at a time, at the script's pace.
async fn tell(fake: &AiFake, req: &TextRequest, step: u32, text: &str) {
    let Some(on_text) = &req.on_text else {
        return;
    };
    let pace = fake.inner.lock().pace;
    for word in text.split_inclusive(' ') {
        if let Some(pace) = pace {
            tokio::time::sleep(pace).await;
        }
        on_text(step, word);
    }
}

/// [`Chat::stream`](crate::Chat::stream) against the script: the text a
/// word at a time. Tools aren't used in streaming mode.
pub(crate) async fn stream(
    fake: &AiFake,
    req: TextRequest,
    tx: &UnboundedSender<Result<StreamChunk>>,
) -> Result<(Usage, bool)> {
    let (system, messages) = initial_messages(&req)?;
    let (reply, usage) = fake.next(FakeRequest {
        model: req.model.clone(),
        system,
        messages,
        tools: Vec::new(),
        structured: false,
        max_tokens: req.max_tokens,
        cache_prompt: req.cache_prompt,
    });
    let (text, cut) = match reply {
        Reply::Text(text, _) => (text, false),
        Reply::CutOff(text) => (text, true),
        Reply::Refusal(why) => return Err(Error::Refused(why)),
        Reply::Error(status, message) => return Err(Error::Api { status, message }),
        Reply::ToolCalls(..) => {
            return Err(Error::Unsupported(
                "AiFake: a tool call in a stream (tools aren't used in streaming mode)".into(),
            ))
        }
    };
    for word in text.split_inclusive(' ') {
        let _ = tx.send(Ok(StreamChunk::Delta(word.to_owned())));
    }
    Ok((usage, cut))
}
