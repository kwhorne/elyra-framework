use tokio::sync::mpsc::UnboundedReceiver;

use crate::{error::Result, response::Usage};

/// Told each piece of text a [`Chat`](crate::Chat) prompt writes as it comes
/// ([`on_text`](crate::Chat::on_text)): the step it's in (0, then one more
/// after each tool step) and the piece.
pub type OnText = std::sync::Arc<dyn Fn(u32, &str) + Send + Sync>;

/// What [`Chat::on_code`](crate::Chat::on_code) is told of the code the model
/// runs in the code execution sandbox: each run's code when it starts, and
/// what it printed when it ends.
#[derive(Clone, Debug, PartialEq)]
pub enum CodeEvent {
    /// A run started: its id (the `server_tool_use` block's) and its code.
    Started { id: String, code: String },
    /// A run ended: whether it exited 0, and its stdout and stderr.
    Finished {
        id: String,
        ok: bool,
        stdout: String,
        stderr: String,
    },
}

/// See [`Chat::on_code`](crate::Chat::on_code).
pub type OnCode = std::sync::Arc<dyn Fn(CodeEvent) + Send + Sync>;

/// One item from a streaming response.
#[derive(Clone, Debug)]
pub enum StreamChunk {
    /// A piece of generated text.
    Delta(String),
    /// The stream finished; carries final token usage.
    Done(Usage),
}

/// A live text stream. Pull chunks with [`next`](TextStream::next), or drain the
/// whole thing with [`collect_text`](TextStream::collect_text).
///
/// ```no_run
/// # async fn demo(ai: elyra_ai::Ai) -> elyra_ai::Result<()> {
/// use elyra_ai::StreamChunk;
/// let mut stream = ai.chat().instructions("Be brief.").stream("Hello");
/// while let Some(chunk) = stream.next().await {
///     match chunk? {
///         StreamChunk::Delta(text) => print!("{text}"),
///         StreamChunk::Done(usage) => eprintln!("\n{usage:?}"),
///     }
/// }
/// # Ok(()) }
/// ```
pub struct TextStream {
    pub(crate) rx: UnboundedReceiver<Result<StreamChunk>>,
    pub(crate) cut_off: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl TextStream {
    /// The next chunk, or `None` when the stream ends.
    pub async fn next(&mut self) -> Option<Result<StreamChunk>> {
        self.rx.recv().await
    }

    /// Whether the answer stopped at the token limit, mid-sentence; known
    /// once [`StreamChunk::Done`] has come. See
    /// [`Response::cut_off`](crate::Response::cut_off).
    pub fn cut_off(&self) -> bool {
        self.cut_off.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Consume the stream, concatenating every text delta into the final string.
    pub async fn collect_text(mut self) -> Result<String> {
        let mut out = String::new();
        while let Some(item) = self.rx.recv().await {
            if let StreamChunk::Delta(text) = item? {
                out.push_str(&text);
            }
        }
        Ok(out)
    }
}
