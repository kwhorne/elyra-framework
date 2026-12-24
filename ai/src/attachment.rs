//! Files and pictures sent with a prompt.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{
    error::{Error, Result},
    message::{Message, Role},
};

/// The largest file read into a prompt. In base64 it fills the 128 MB a
/// request may be at Anthropic; the providers' own limits are often lower.
const MAX_BYTES: u64 = 90 * 1024 * 1024;

/// An image, a PDF or a text file sent with a prompt: with
/// [`Chat::attach`](crate::Chat::attach), or on a message of a conversation
/// with [`Message::attach`].
///
/// ```no_run
/// use elyra_ai::{Ai, Attachment};
///
/// # async fn demo(ai: Ai) -> elyra_ai::Result<()> {
/// let total = ai
///     .chat()
///     .attach(Attachment::from_path("invoice.pdf"))
///     .prompt("What's the total, with VAT?")
///     .await?;
/// # Ok(()) }
/// ```
///
/// Images are PNG, JPEG, GIF and WebP. Text is anything in UTF-8: Markdown,
/// CSV, JSON, source code. Other formats (Word, Excel) are refused with
/// [`Error::Attachment`]: send them as a PDF or as text.
///
/// The model is told the file's name, never its path.
///
/// As JSON (a kept conversation), an attachment is its bytes or its URL. One
/// from a path has to be [`read`](Self::read) first, and none is decoded
/// from a path: JSON that comes from a page must not choose a file to send.
#[derive(Clone, PartialEq, Eq)]
pub struct Attachment {
    source: Source,
    media_type: Option<String>,
    name: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
enum Source {
    Bytes(Arc<[u8]>),
    Url(String),
    Path(PathBuf),
}

/// What a provider is given: the kind decides the block it's sent as.
#[derive(Debug, PartialEq)]
pub(crate) enum Content<'a> {
    Image(Data<'a>),
    Pdf(Data<'a>),
    Text(&'a str),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Data<'a> {
    Base64 { media_type: &'a str, data: String },
    Url(&'a str),
}

impl Data<'_> {
    /// As one URL: the file's own, or a `data:` URL holding it.
    pub(crate) fn url(&self) -> String {
        match self {
            Data::Base64 { media_type, data } => format!("data:{media_type};base64,{data}"),
            Data::Url(url) => (*url).to_owned(),
        }
    }
}

impl Attachment {
    /// The file at `path`, read when the prompt runs. What it is is told by
    /// its content, not its extension. Takes a `ChosenFile` too:
    /// `Attachment::from_path(&file)`.
    pub fn from_path(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        Self {
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()),
            media_type: None,
            source: Source::Path(path),
        }
    }

    /// `bytes` of the type `media_type`: `image/png`, `application/pdf`,
    /// `text/csv`.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>, media_type: impl AsRef<str>) -> Self {
        Self {
            source: Source::Bytes(bytes.into().into()),
            media_type: Some(normalized(media_type.as_ref())),
            name: None,
        }
    }

    /// An image or a PDF the provider fetches itself, so the URL has to be
    /// public. A PDF by URL needs Anthropic, or OpenAI with web search.
    pub fn from_url(url: impl Into<String>, media_type: impl AsRef<str>) -> Self {
        Self {
            source: Source::Url(url.into()),
            media_type: Some(normalized(media_type.as_ref())),
            name: None,
        }
    }

    /// The name the model is told, instead of the file's own.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The type, instead of what the content says.
    pub fn content_type(mut self, media_type: impl AsRef<str>) -> Self {
        self.media_type = Some(normalized(media_type.as_ref()));
        self
    }

    /// With the file read, so the attachment no longer needs it: to keep a
    /// conversation, or to answer for a file that can't be read before the
    /// prompt. An attachment that isn't from a path is only checked.
    pub async fn read(mut self) -> Result<Self> {
        if let Source::Path(path) = &self.source {
            let failed = |e: std::io::Error| self.error(e);
            let meta = tokio::fs::metadata(path).await.map_err(failed)?;
            if !meta.is_file() {
                return Err(self.error("not a file"));
            }
            if meta.len() > MAX_BYTES {
                return Err(self.error(format!(
                    "{} MB is more than a prompt takes ({} MB)",
                    meta.len().div_ceil(1024 * 1024),
                    MAX_BYTES / (1024 * 1024)
                )));
            }
            let bytes = tokio::fs::read(path).await.map_err(failed)?;
            if self.media_type.is_none() {
                self.media_type = sniffed(&bytes).map(str::to_owned);
            }
            self.source = Source::Bytes(bytes.into());
        }
        self.content()?;
        Ok(self)
    }

    /// What to send. The file has to be read.
    pub(crate) fn content(&self) -> Result<Content<'_>> {
        let media_type = self.media_type.as_deref().unwrap_or_default();
        let image = matches!(
            media_type,
            "image/png" | "image/jpeg" | "image/gif" | "image/webp"
        );
        let pdf = media_type == "application/pdf";
        if let Source::Bytes(bytes) = &self.source {
            if bytes.is_empty() {
                return Err(self.error("it's empty"));
            }
        }
        match &self.source {
            Source::Path(_) => Err(self.error("it hasn't been read")),
            Source::Bytes(bytes) if image || pdf => {
                let data = Data::Base64 {
                    media_type,
                    data: STANDARD.encode(bytes),
                };
                Ok(if pdf {
                    Content::Pdf(data)
                } else {
                    Content::Image(data)
                })
            }
            Source::Url(url) if image => Ok(Content::Image(Data::Url(url))),
            Source::Url(url) if pdf => Ok(Content::Pdf(Data::Url(url))),
            Source::Bytes(bytes) if is_text(media_type) => std::str::from_utf8(bytes)
                .map(|text| Content::Text(text.trim_start_matches('\u{feff}')))
                .map_err(|_| self.error("its text isn't UTF-8")),
            Source::Url(_) if is_text(media_type) => {
                Err(self.error("text by URL isn't supported: fetch it, and attach its bytes"))
            }
            _ => Err(self.error(
                "a model reads images (PNG, JPEG, GIF, WebP), PDFs and UTF-8 text; \
                 convert it to one of them",
            )),
        }
    }

    /// The name to call it by, when it has one.
    pub(crate) fn label(&self) -> Option<&str> {
        self.name.as_deref().filter(|n| !n.is_empty())
    }

    /// Feed what makes two attachments the same to `h`. The file has to be
    /// read.
    pub(crate) fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.media_type.hash(h);
        self.name.hash(h);
        match &self.source {
            Source::Bytes(bytes) => (0u8, bytes).hash(h),
            Source::Url(url) => (1u8, url).hash(h),
            Source::Path(path) => (2u8, path).hash(h),
        }
    }

    fn error(&self, why: impl std::fmt::Display) -> Error {
        let what = self.label().unwrap_or("the attachment");
        Error::Attachment(format!("{what}: {why}"))
    }
}

/// Every attachment in `messages` read and checked, before any provider is
/// asked.
pub(crate) async fn read_all(messages: &mut [Message]) -> Result<()> {
    for message in messages {
        if message.attachments.is_empty() {
            continue;
        }
        if message.role != Role::User {
            return Err(Error::Attachment(format!(
                "only a user message can have attachments, not one from the {}",
                message.role.as_str()
            )));
        }
        for attachment in &mut message.attachments {
            *attachment = attachment.clone().read().await?;
        }
    }
    Ok(())
}

/// `Text/CSV; charset=utf-8` as `text/csv`, and `image/jpg` as the type it
/// is.
fn normalized(media_type: &str) -> String {
    let bare = media_type.split(';').next().unwrap_or_default().trim();
    match bare.to_ascii_lowercase().as_str() {
        "image/jpg" => "image/jpeg".into(),
        other => other.into(),
    }
}

fn is_text(media_type: &str) -> bool {
    media_type.starts_with("text/")
        || media_type.ends_with("+json")
        || media_type.ends_with("+xml")
        || matches!(
            media_type,
            "application/json"
                | "application/x-ndjson"
                | "application/xml"
                | "application/yaml"
                | "application/toml"
                | "application/javascript"
                | "application/sql"
        )
}

/// What `bytes` are, by how they start; `None` for something no model reads.
fn sniffed(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if bytes.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else if !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok() {
        Some("text/plain")
    } else {
        None
    }
}

/// Without the bytes: an attachment ends up in logs with its message.
impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("Attachment");
        out.field("name", &self.name)
            .field("media_type", &self.media_type);
        match &self.source {
            Source::Bytes(bytes) => out.field("bytes", &bytes.len()),
            Source::Url(url) => out.field("url", url),
            Source::Path(path) => out.field("path", path),
        }
        .finish()
    }
}

#[derive(Serialize, Deserialize)]
struct Kept {
    media_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    data: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

impl Serialize for Attachment {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let (data, url) =
            match &self.source {
                Source::Bytes(bytes) => (Some(STANDARD.encode(bytes)), None),
                Source::Url(url) => (None, Some(url.clone())),
                Source::Path(_) => return Err(serde::ser::Error::custom(
                    "an attachment from a path is kept once it's read: `attachment.read().await`",
                )),
            };
        Kept {
            media_type: self.media_type.clone().unwrap_or_default(),
            name: self.name.clone(),
            data,
            url,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Attachment {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;
        let kept = Kept::deserialize(deserializer)?;
        let source = match (kept.data, kept.url) {
            (Some(data), None) => {
                Source::Bytes(STANDARD.decode(data).map_err(D::Error::custom)?.into())
            }
            (None, Some(url)) => Source::Url(url),
            _ => return Err(D::Error::custom("an attachment has either `data` or `url`")),
        };
        Ok(Self {
            source,
            media_type: Some(normalized(&kept.media_type)),
            name: kept.name,
        })
    }
}
