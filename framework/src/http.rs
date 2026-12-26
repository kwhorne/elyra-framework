//! An HTTP client — Laravel's `Http` facade, in Rust (RFC 0005). Behind the
//! `http` feature; `App` binds one, so a command resolves it:
//!
//! ```ignore
//! let res = ctx.get::<Http>()
//!     .get("https://api.example.com/rates")
//!     .query(&[("base", "NOK")])
//!     .timeout(Duration::from_secs(10))
//!     .retry(3, Duration::from_millis(200))
//!     .send()
//!     .await?;
//! let rates: Rates = res.json()?;
//! ```
//!
//! - It asks for JSON (`Accept: application/json`) and sends JSON bodies,
//!   unless [`Request::header`] says otherwise.
//! - Every request has a timeout (30 s unless set). Retries happen only on a
//!   failed connection or a `5xx`, and only for idempotent methods unless
//!   [`Request::retry_any_method`] says otherwise.
//! - HTTPS only, except to loopback — redirects included. A redirect to
//!   another host doesn't carry `Authorization` or cookies.
//! - A response other than a success is still a [`Response`]: the caller
//!   decides what a `404` means. Only a request that got no answer is an
//!   [`HttpError`].
//! - Logs (`elyra::http`) carry the method, host, path, status and duration:
//!   never the query, the body or a header, which can hold personal data or
//!   a token.
//!
//! Files (RFC 0009): [`Request::attach`] makes a `multipart/form-data` body
//! whose files are streamed from disk, and [`Request::download_to`] /
//! [`Request::download_into`] stream an answer to disk. Neither holds the
//! file in memory. For both, the timeout is the time without progress, and
//! [`Request::on_progress`] reports how far it has got.
//!
//! ```ignore
//! http.post("https://api.example.com/receipts")
//!     .attach("receipt", "/Users/ada/Desktop/receipt.pdf")
//!     .field("amount", "129.00")
//!     .send()
//!     .await?;
//! let saved = http.get("https://api.example.com/export").download_into(&folder).await?;
//! ```
//!
//! Tests swap in a fake that answers from a table and records what was sent:
//! [`HttpFake`].

mod files;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use reqwest::Url;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

#[cfg(all(feature = "backend", feature = "database"))]
pub(crate) use files::clean_file_name;
#[cfg(feature = "system")]
pub(crate) use files::guess_type;
pub use files::Progress;
pub(crate) use files::{Cancel, Part, PartBody, SaveTo};
use files::{Incoming, Meter, OnProgress};

/// How long a request may take unless [`Request::timeout`] says otherwise.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// The largest response body read, so a misbehaving server can't fill memory.
pub const MAX_BODY: usize = 32 * 1024 * 1024;

/// The most redirects followed.
const MAX_REDIRECTS: usize = 10;

/// A request that got no usable answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    /// No answer: the connection, DNS, TLS, or the timeout.
    #[error("unreachable: {0}")]
    Unreachable(String),
    /// Not HTTPS, and not to loopback.
    #[error("refusing `{0}`: only HTTPS, except to loopback")]
    Insecure(String),
    #[error("invalid URL `{0}`")]
    InvalidUrl(String),
    /// The query or body couldn't be encoded.
    #[error("couldn't encode the request: {0}")]
    Encode(String),
    /// The body isn't the type asked for.
    #[error("couldn't decode the response: {0}")]
    Decode(String),
    #[error("the response is larger than {MAX_BODY} bytes")]
    TooLarge,
    /// A file to send or to save to couldn't be read or written. It names
    /// the file, not its folder.
    #[error("file: {0}")]
    File(String),
    /// A file's size or modification time changed while it was sent, so
    /// what arrived could be half of two versions.
    #[error("`{0}` changed while it was being sent")]
    FileChanged(String),
    /// The transfer was cancelled (`Transfers::cancel`).
    #[error("cancelled")]
    Cancelled,
}

impl From<HttpError> for crate::Error {
    fn from(e: HttpError) -> Self {
        crate::Error::Command(e.to_string())
    }
}

/// The client. Cheap to clone; clones share their connection pool.
#[derive(Clone)]
pub struct Http {
    client: reqwest::Client,
    fake: Option<HttpFake>,
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

impl Http {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= MAX_REDIRECTS {
                    attempt.error("too many redirects")
                } else if !secure(attempt.url()) {
                    let to = attempt.url().to_string();
                    attempt.error(format!("redirected to `{to}`, which isn't HTTPS"))
                } else {
                    // reqwest drops `Authorization` and cookies when the host
                    // or port changes.
                    attempt.follow()
                }
            }))
            .build()
            .expect("an HTTP client with no unusual settings builds");
        Self { client, fake: None }
    }

    /// A client that never touches the network: `fake` answers, and records
    /// what was sent. Bind it with `App::swap(Http::fake(fake.clone()))`.
    pub fn fake(fake: HttpFake) -> Self {
        Self {
            fake: Some(fake),
            ..Self::new()
        }
    }

    pub fn get(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::Get, url)
    }

    pub fn post(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::Post, url)
    }

    pub fn put(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::Put, url)
    }

    pub fn patch(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::Patch, url)
    }

    pub fn delete(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::Delete, url)
    }

    pub fn request(&self, method: Method, url: impl AsRef<str>) -> Request {
        Request {
            http: self.clone(),
            method,
            url: url.as_ref().to_owned(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
            parts: Vec::new(),
            on_progress: None,
            cancel: None,
            timeout: DEFAULT_TIMEOUT,
            retries: 0,
            retry_sleep: Duration::ZERO,
            retry_any: false,
            encode_error: None,
        }
    }
}

/// An HTTP method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }

    /// Whether repeating it can't do more than doing it once.
    pub fn idempotent(self) -> bool {
        !matches!(self, Method::Post | Method::Patch)
    }

    fn reqwest(self) -> reqwest::Method {
        match self {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Patch => reqwest::Method::PATCH,
            Method::Delete => reqwest::Method::DELETE,
        }
    }
}

/// A request being built; [`send`](Request::send) sends it.
pub struct Request {
    http: Http,
    method: Method,
    url: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    /// A `multipart/form-data` body, when there are parts.
    parts: Vec<Part>,
    on_progress: Option<OnProgress>,
    cancel: Option<Arc<Cancel>>,
    timeout: Duration,
    retries: u32,
    retry_sleep: Duration,
    retry_any: bool,
    encode_error: Option<String>,
}

impl Request {
    /// Query parameters: a struct or map of scalars, or pairs. A `None`
    /// field is left out; a list repeats its key as `key[]`, as Laravel reads it.
    pub fn query(mut self, query: &impl Serialize) -> Self {
        match serde_json::to_value(query) {
            Ok(value) => {
                if let Err(e) = flatten_query(&value, &mut self.query) {
                    self.encode_error.get_or_insert(e);
                }
            }
            Err(e) => {
                self.encode_error.get_or_insert(e.to_string());
            }
        }
        self
    }

    /// A header, in place of one already set under the same name — the
    /// defaults too: `.header("Accept", "text/csv")` asks for CSV alone.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name = name.into();
        self.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(&name));
        self.headers.push((name, value.into()));
        self
    }

    /// A header the caller hasn't set, before or after.
    fn default_header(self, name: &str, value: &str) -> Self {
        if self.has_header(name) {
            return self;
        }
        self.header(name, value)
    }

    fn has_header(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case(name))
    }

    /// What goes on the wire: the headers set, and `Accept` if it isn't one
    /// of them.
    fn sent_headers(&self) -> impl Iterator<Item = (&str, &str)> {
        let accept = (!self.has_header("Accept")).then_some(("Accept", "application/json"));
        accept
            .into_iter()
            .chain(self.headers.iter().map(|(k, v)| (k.as_str(), v.as_str())))
    }

    /// `Authorization: Bearer <token>`.
    pub fn token(self, token: &str) -> Self {
        self.header("Authorization", format!("Bearer {token}"))
    }

    /// A JSON body, sent as `application/json` unless a `Content-Type` is set.
    pub fn json(mut self, body: &impl Serialize) -> Self {
        match serde_json::to_vec(body) {
            Ok(bytes) => return self.raw_json(bytes),
            Err(e) => {
                self.encode_error.get_or_insert(e.to_string());
            }
        }
        self
    }

    /// A file, streamed from disk as a `multipart/form-data` part named
    /// `name`, with its own file name and a type guessed from its extension.
    /// What Laravel reads with `$request->file('name')`.
    pub fn attach(mut self, name: impl Into<String>, path: impl AsRef<Path>) -> Self {
        self.parts.push(Part::file(name.into(), path.as_ref()));
        self
    }

    /// A file, sent under another file name and type.
    pub fn attach_as(
        mut self,
        name: impl Into<String>,
        path: impl AsRef<Path>,
        file_name: impl Into<String>,
        content_type: impl Into<String>,
    ) -> Self {
        let mut part = Part::file(name.into(), path.as_ref());
        part.file_name = Some(file_name.into());
        part.content_type = Some(content_type.into());
        self.parts.push(part);
        self
    }

    /// Bytes, sent as a file part.
    pub fn attach_bytes(
        mut self,
        name: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
        file_name: impl Into<String>,
        content_type: impl Into<String>,
    ) -> Self {
        self.parts.push(Part {
            name: name.into(),
            body: PartBody::Bytes(bytes.into()),
            file_name: Some(file_name.into()),
            content_type: Some(content_type.into()),
        });
        self
    }

    /// A text field beside the files.
    pub fn field(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.parts.push(Part::text(name.into(), value.into()));
        self
    }

    /// A struct's or map's fields as text fields, as [`query`](Self::query)
    /// flattens them: `None` left out, a list as `key[]`, `true` as `1`.
    pub fn fields(mut self, fields: &impl Serialize) -> Self {
        let mut pairs = Vec::new();
        let flattened = serde_json::to_value(fields)
            .map_err(|e| e.to_string())
            .and_then(|value| flatten_query(&value, &mut pairs));
        match flattened {
            Ok(()) => self
                .parts
                .extend(pairs.into_iter().map(|(k, v)| Part::text(k, v))),
            Err(e) => {
                self.encode_error.get_or_insert(e);
            }
        }
        self
    }

    /// Called as a transfer's files are sent, or its download arrives, with
    /// the bytes so far and the total when it's known. A retry starts again
    /// from zero.
    pub fn on_progress(mut self, report: impl Fn(Progress) + Send + Sync + 'static) -> Self {
        self.on_progress = Some(Arc::new(report));
        self
    }

    /// How long a request may take. For a transfer (a file attached, or a
    /// download) it's how long it may go without progress instead.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Try again up to `times` more, `sleep` apart, after a failed
    /// connection or a `5xx` — for a method that's safe to repeat.
    pub fn retry(mut self, times: u32, sleep: Duration) -> Self {
        self.retries = times;
        self.retry_sleep = sleep;
        self
    }

    /// Retry a `POST` or `PATCH` too — when the server makes it safe (an
    /// idempotency key, say).
    pub fn retry_any_method(mut self) -> Self {
        self.retry_any = true;
        self
    }

    /// The URL as it will be sent, query included — what the offline copy
    /// is kept under (RFC 0007).
    #[cfg_attr(not(feature = "database"), allow(dead_code))]
    pub(crate) fn full_url(&self) -> String {
        let Ok(mut url) = Url::parse(&self.url) else {
            return self.url.clone();
        };
        if !self.query.is_empty() {
            url.query_pairs_mut()
                .extend_pairs(self.query.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        }
        url.to_string()
    }

    /// The query, encoded as it will be sent; `None` without one.
    #[cfg_attr(not(feature = "database"), allow(dead_code))]
    pub(crate) fn query_string(&self) -> Option<String> {
        if self.query.is_empty() {
            return None;
        }
        let mut url = Url::parse("http://localhost/").ok()?;
        url.query_pairs_mut()
            .extend_pairs(self.query.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        url.query().map(str::to_owned)
    }

    #[cfg_attr(not(feature = "database"), allow(dead_code))]
    pub(crate) fn body_bytes(&self) -> Option<&[u8]> {
        self.body.as_deref()
    }

    #[cfg_attr(not(feature = "database"), allow(dead_code))]
    pub(crate) fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// A JSON body already encoded, as a write the outbox kept is.
    pub(crate) fn raw_json(mut self, body: Vec<u8>) -> Self {
        self.body = Some(body);
        self.default_header("Content-Type", "application/json")
    }

    /// Send it, with the retries asked for.
    pub async fn send(self) -> Result<Response, HttpError> {
        self.run(None).await
    }

    /// Stream a successful answer's body into `path`, replacing it: a path
    /// the user chose in a save dialog. It's written to `<path>.part` first
    /// and renamed when complete. An answer other than a success isn't
    /// saved: it's returned as [`send`](Self::send) would, and
    /// [`Response::saved_to`] is `None`.
    pub async fn download_to(self, path: impl AsRef<Path>) -> Result<Response, HttpError> {
        self.run(Some(SaveTo::File(path.as_ref().to_owned()))).await
    }

    /// Stream a successful answer's body into a new file in `dir`, named as
    /// the server says (`Content-Disposition`, else the URL's last segment),
    /// cleaned of anything that could leave `dir`, and numbered when the name
    /// is taken: `invoice (1).pdf`. [`Response::saved_to`] says where.
    pub async fn download_into(self, dir: impl AsRef<Path>) -> Result<Response, HttpError> {
        self.run(Some(SaveTo::Into(dir.as_ref().to_owned()))).await
    }

    /// The multipart parts, as they'll be sent.
    #[cfg_attr(not(all(feature = "backend", feature = "database")), allow(dead_code))]
    pub(crate) fn parts(&self) -> &[Part] {
        &self.parts
    }

    #[cfg_attr(not(all(feature = "backend", feature = "database")), allow(dead_code))]
    pub(crate) fn method(&self) -> Method {
        self.method
    }

    /// Stop it, at any point, when `cancel` is cancelled: `HttpError::Cancelled`.
    #[cfg_attr(not(feature = "backend"), allow(dead_code))]
    pub(crate) fn cancel_with(mut self, cancel: Arc<Cancel>) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// The files and bytes attached: (field, file name, size when known).
    #[cfg_attr(not(feature = "backend"), allow(dead_code))]
    pub(crate) fn attachments(&self) -> Vec<(String, Option<String>, Option<u64>)> {
        self.parts
            .iter()
            .filter_map(|part| match &part.body {
                PartBody::Text(_) => None,
                PartBody::Bytes(bytes) => Some((
                    part.name.clone(),
                    part.file_name.clone(),
                    Some(bytes.len() as u64),
                )),
                PartBody::File(path) => Some((
                    part.name.clone(),
                    part.file_name.clone(),
                    std::fs::metadata(path).ok().map(|m| m.len()),
                )),
            })
            .collect()
    }

    /// PHP reads files only from a `POST`: with parts, a `PUT`, `PATCH` or
    /// `DELETE` is sent as a `POST` with `_method`, which Laravel routes as
    /// the method it names.
    #[cfg_attr(not(feature = "backend"), allow(dead_code))]
    pub(crate) fn spoof_method(mut self) -> Self {
        if !self.parts.is_empty() && !matches!(self.method, Method::Post | Method::Get) {
            let method = self.method;
            self.method = Method::Post;
            self.parts
                .insert(0, Part::text("_method".into(), method.as_str().to_owned()));
        }
        self
    }

    /// Send it, or save a successful answer when `save` says where.
    pub(crate) async fn run(self, save: Option<SaveTo>) -> Result<Response, HttpError> {
        if let Some(e) = &self.encode_error {
            return Err(HttpError::Encode(e.clone()));
        }
        if self.body.is_some() && !self.parts.is_empty() {
            return Err(HttpError::Encode(
                "a request has a JSON body or multipart parts, not both".into(),
            ));
        }
        let mut url = Url::parse(&self.url).map_err(|_| HttpError::InvalidUrl(self.url.clone()))?;
        if !secure(&url) {
            return Err(HttpError::Insecure(self.url.clone()));
        }
        if !self.query.is_empty() {
            url.query_pairs_mut()
                .extend_pairs(self.query.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        }
        let may_retry = self.retry_any || self.method.idempotent();
        let mut attempt = 0;
        loop {
            let started = Instant::now();
            let outcome = match &self.cancel {
                Some(cancel) => tokio::select! {
                    outcome = self.once(&url, save.as_ref()) => outcome,
                    () = cancel.cancelled() => Err(HttpError::Cancelled),
                },
                None => self.once(&url, save.as_ref()).await,
            };
            let retry = may_retry
                && attempt < self.retries
                && match &outcome {
                    Ok(res) => res.status >= 500,
                    Err(HttpError::Unreachable(_)) => true,
                    Err(_) => false,
                };
            match &outcome {
                Ok(res) => crate::info!(
                    target: "elyra::http",
                    "{} {}{} → {}{} in {:?}",
                    self.method.as_str(),
                    url.host_str().unwrap_or_default(),
                    url.path(),
                    res.status,
                    res.transferred
                        .map(|n| format!(" ({n} bytes)"))
                        .unwrap_or_default(),
                    started.elapsed()
                ),
                Err(e) => crate::warn!(
                    target: "elyra::http",
                    "{} {}{} failed: {}",
                    self.method.as_str(),
                    url.host_str().unwrap_or_default(),
                    url.path(),
                    // The kind, not the detail: it can echo the URL.
                    match e {
                        HttpError::Unreachable(_) => "unreachable",
                        HttpError::TooLarge => "too large",
                        HttpError::File(_) => "a file",
                        HttpError::FileChanged(_) => "a file changed",
                        HttpError::Cancelled => "cancelled",
                        _ => "error",
                    }
                ),
            }
            if !retry {
                return outcome;
            }
            attempt += 1;
            if !self.retry_sleep.is_zero() {
                tokio::time::sleep(self.retry_sleep).await;
            }
        }
    }

    /// A transfer: a file or bytes attached, or a download. Its timeout is
    /// the time without progress.
    fn is_transfer(&self, save: Option<&SaveTo>) -> bool {
        save.is_some() || self.parts.iter().any(Part::is_payload)
    }

    async fn once(&self, url: &Url, save: Option<&SaveTo>) -> Result<Response, HttpError> {
        if let Some(fake) = &self.http.fake {
            if let Some(wait) = fake.delay_for(self.method, url) {
                tokio::time::sleep(wait).await;
            }
            let res = fake.answer(self, url)?;
            return match save {
                Some(to) if res.ok() => {
                    let meter = Meter::new(Some(res.body.len() as u64), self.on_progress.clone());
                    let disposition = res.header("content-disposition").map(str::to_owned);
                    let incoming = Incoming::Fake(Some(res.body), disposition);
                    let saved = files::save(incoming, to, url, &meter).await?;
                    Ok(Response {
                        status: res.status,
                        headers: res.headers,
                        body: Vec::new(),
                        stale_since: None,
                        saved: Some(saved),
                        transferred: Some(meter.done()),
                    })
                }
                _ => Ok(res),
            };
        }
        // Each attempt reads the files again, from the start.
        let mut snapshots = Vec::new();
        for part in &self.parts {
            if let PartBody::File(path) = &part.body {
                snapshots.push(files::snapshot(path).await?);
            }
        }
        let total = self
            .parts
            .iter()
            .try_fold(0u64, |sum, part| match &part.body {
                PartBody::Bytes(bytes) => Some(sum + bytes.len() as u64),
                _ => Some(sum),
            });
        let upload_total = total.map(|t| t + snapshots.iter().map(|s| s.len).sum::<u64>());
        let transfer = self.is_transfer(save);
        let meter = Meter::new(
            if save.is_some() { None } else { upload_total },
            self.on_progress.clone(),
        );

        let mut builder = self.http.client.request(self.method.reqwest(), url.clone());
        if !transfer {
            builder = builder.timeout(self.timeout);
        }
        for (name, value) in self.sent_headers() {
            builder = builder.header(name, value);
        }
        if let Some(body) = &self.body {
            builder = builder.body(body.clone());
        }
        if !self.parts.is_empty() {
            builder = builder.multipart(self.form(&snapshots, &meter)?);
        }
        let work = async {
            let res = builder.send().await.map_err(unreachable)?;
            self.answer(res, url, save, &meter).await
        };
        let outcome = if transfer {
            files::within_idle(&meter, self.timeout, work)
                .await
                .unwrap_or_else(|| {
                    Err(HttpError::Unreachable(format!(
                        "no progress for {:?}",
                        self.timeout
                    )))
                })
        } else {
            work.await
        };
        // A file that failed or changed shows as a broken connection to
        // reqwest; say what it was.
        match (outcome, meter.failure()) {
            (Err(_), Some(failure)) => Err(failure),
            (outcome, _) => outcome,
        }
    }

    /// The multipart form, its files and bytes streamed through `meter`.
    fn form(
        &self,
        snapshots: &[files::Snapshot],
        meter: &Arc<Meter>,
    ) -> Result<reqwest::multipart::Form, HttpError> {
        use reqwest::multipart;
        let mut form = multipart::Form::new();
        let mut snapshots = snapshots.iter();
        for part in &self.parts {
            let mut built = match &part.body {
                PartBody::Text(text) => multipart::Part::text(text.clone()),
                PartBody::Bytes(bytes) => multipart::Part::stream_with_length(
                    reqwest::Body::wrap_stream(files::bytes_stream(bytes.clone(), meter.clone())),
                    bytes.len() as u64,
                ),
                PartBody::File(path) => {
                    let snapshot = *snapshots.next().expect("a snapshot per file");
                    multipart::Part::stream_with_length(
                        reqwest::Body::wrap_stream(files::file_stream(
                            path.clone(),
                            snapshot,
                            meter.clone(),
                        )),
                        snapshot.len,
                    )
                }
            };
            if let Some(file_name) = &part.file_name {
                built = built.file_name(file_name.clone());
            }
            if let Some(content_type) = &part.content_type {
                built = built
                    .mime_str(content_type)
                    .map_err(|e| HttpError::Encode(format!("`{content_type}`: {e}")))?;
            }
            form = form.part(part.name.clone(), built);
        }
        Ok(form)
    }

    /// Read the answer, or save it when a download asked to and it's a
    /// success.
    async fn answer(
        &self,
        mut res: reqwest::Response,
        url: &Url,
        save: Option<&SaveTo>,
        meter: &Meter,
    ) -> Result<Response, HttpError> {
        let status = res.status().as_u16();
        let headers: Vec<(String, String)> = res
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
            .collect();
        let transferred = self.is_transfer(save).then(|| meter.done());
        if let Some(to) = save.filter(|_| (200..300).contains(&status)) {
            // The same meter: the timeout watches its progress.
            meter.set_total(res.content_length());
            let saved = files::save(Incoming::Real(res), to, url, meter).await?;
            return Ok(Response {
                status,
                headers,
                body: Vec::new(),
                stale_since: None,
                saved: Some(saved),
                transferred: Some(meter.done()),
            });
        }
        if res.content_length().is_some_and(|n| n > MAX_BODY as u64) {
            return Err(HttpError::TooLarge);
        }
        let mut body = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(unreachable)? {
            if body.len() + chunk.len() > MAX_BODY {
                return Err(HttpError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Response {
            status,
            headers,
            body,
            stale_since: None,
            saved: None,
            transferred,
        })
    }
}

fn unreachable(e: reqwest::Error) -> HttpError {
    // reqwest's message names the URL; keep the cause without it — and the
    // causes under it, which say what actually went wrong.
    let e = e.without_url();
    let mut message = e.to_string();
    let mut source = std::error::Error::source(&e);
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    HttpError::Unreachable(message)
}

/// HTTPS, or anything to loopback.
fn secure(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => match url.host_str() {
            Some("localhost") => true,
            Some(host) => host
                .trim_start_matches('[')
                .trim_end_matches(']')
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback()),
            None => false,
        },
        _ => false,
    }
}

fn flatten_query(value: &Value, out: &mut Vec<(String, String)>) -> Result<(), String> {
    match value {
        Value::Object(map) => map.iter().try_for_each(|(k, v)| query_pair(k, v, out)),
        // Pairs: `[("base", "NOK")]`.
        Value::Array(pairs) => {
            pairs
                .iter()
                .try_for_each(|p| match p.as_array().map(Vec::as_slice) {
                    Some([Value::String(k), v]) => query_pair(k, v, out),
                    _ => Err("a query is a struct, a map, or key-value pairs".into()),
                })
        }
        Value::Null => Ok(()),
        _ => Err("a query is a struct, a map, or key-value pairs".into()),
    }
}

/// One key of a query, as PHP reads it (RFC 0071): a scalar `key=v`, a list
/// `key[]=a&key[]=b` (a list of maps `key[0][sub]=…`), a map `key[sub]=…`,
/// at any depth; `null` and empty lists and maps are left out. A `bool` is
/// `1` or `0`, as Laravel's `boolean()` reads it.
fn query_pair(key: &str, v: &Value, out: &mut Vec<(String, String)>) -> Result<(), String> {
    match v {
        Value::Null => Ok(()),
        Value::String(s) => {
            out.push((key.to_owned(), s.clone()));
            Ok(())
        }
        Value::Number(n) => {
            out.push((key.to_owned(), n.to_string()));
            Ok(())
        }
        Value::Bool(b) => {
            out.push((key.to_owned(), if *b { "1" } else { "0" }.to_owned()));
            Ok(())
        }
        Value::Array(items) => {
            let scalars = items
                .iter()
                .all(|item| !matches!(item, Value::Array(_) | Value::Object(_)));
            items.iter().enumerate().try_for_each(|(i, item)| {
                let at = if scalars {
                    format!("{key}[]")
                } else {
                    format!("{key}[{i}]")
                };
                query_pair(&at, item, out)
            })
        }
        Value::Object(map) => map
            .iter()
            .try_for_each(|(k, item)| query_pair(&format!("{key}[{k}]"), item, out)),
    }
}

/// An answer: any status, the headers, and the body (read whole), or where
/// a download saved it.
#[derive(Debug, Clone)]
pub struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    stale_since: Option<std::time::SystemTime>,
    saved: Option<PathBuf>,
    /// A transfer's bytes sent or received, for the log.
    transferred: Option<u64>,
}

impl Response {
    /// The last answer kept for working offline (RFC 0007), from `stored`.
    #[cfg_attr(not(feature = "database"), allow(dead_code))]
    pub(crate) fn copy(status: u16, body: Vec<u8>, stored: std::time::SystemTime) -> Self {
        Self {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body,
            stale_since: Some(stored),
            saved: None,
            transferred: None,
        }
    }

    /// The same answer with another body: a read with the writes not yet
    /// confirmed applied (RFC 0039).
    #[cfg(feature = "backend")]
    pub(crate) fn with_body(mut self, body: Vec<u8>) -> Self {
        self.body = body;
        self
    }

    /// Where a download saved the body; `None` for an answer that isn't a
    /// success, which isn't saved, or a request that isn't a download.
    pub fn saved_to(&self) -> Option<&Path> {
        self.saved.as_deref()
    }

    /// When the answer was kept, if it's the offline copy rather than the
    /// server's answer now (`Backend::offline`, RFC 0007).
    pub fn stale_since(&self) -> Option<std::time::SystemTime> {
        self.stale_since
    }

    pub fn status(&self) -> u16 {
        self.status
    }

    /// `2xx`.
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// A header, by name in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn bytes(&self) -> &[u8] {
        &self.body
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The body as `T`.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, HttpError> {
        serde_json::from_slice(&self.body).map_err(|e| HttpError::Decode(e.to_string()))
    }
}

/// A fake for tests: answers from a table, and records each request. Clones
/// share the table and the record.
///
/// ```ignore
/// let fake = HttpFake::new()
///     .get("https://api.example.com/rates", 200, json!({ "NOK": 1 }))
///     .post("https://api.example.com/orders", 422, json!({ "errors": {} }));
/// let app = TestApp::new(app().swap(Http::fake(fake.clone())));
/// // …
/// fake.assert_sent("POST", "https://api.example.com/orders");
/// ```
#[derive(Clone, Default)]
pub struct HttpFake {
    inner: Arc<FakeInner>,
}

#[derive(Default)]
struct FakeInner {
    routes: Mutex<Vec<(Method, String, FakeAnswer)>>,
    sent: Mutex<Vec<Sent>>,
    /// `.slow(..)`: how long these answers take.
    delays: Mutex<Vec<(Method, String, std::time::Duration)>>,
}

#[derive(Clone)]
enum FakeAnswer {
    Respond(u16, Vec<(String, String)>, Vec<u8>),
    Unreachable,
}

/// A request the fake received.
#[derive(Debug, Clone)]
pub struct Sent {
    pub method: &'static str,
    /// The full URL, query included.
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// The JSON body, if there was one.
    pub body: Option<Value>,
    /// A `multipart/form-data` body's parts, in order.
    pub parts: Vec<SentPart>,
}

impl Sent {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The (last) part named `name`.
    pub fn part(&self, name: &str) -> Option<&SentPart> {
        self.parts.iter().rev().find(|p| p.name == name)
    }
}

/// A multipart part the fake received: a field, or a file with its name,
/// type and contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentPart {
    pub name: String,
    pub file_name: Option<String>,
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

impl SentPart {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

impl HttpFake {
    pub fn new() -> Self {
        Self::default()
    }

    /// Answer `method url` (the query ignored; a trailing `*` matches any
    /// rest) with `status` and a JSON `body`. Added later, matched first.
    pub fn on(self, method: Method, url: impl Into<String>, status: u16, body: Value) -> Self {
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        self.inner.routes.lock().push((
            method,
            url.into(),
            FakeAnswer::Respond(
                status,
                vec![("content-type".into(), "application/json".into())],
                bytes,
            ),
        ));
        self
    }

    /// Answer with headers too (`Retry-After`, say).
    pub fn on_with_headers(
        self,
        method: Method,
        url: impl Into<String>,
        status: u16,
        headers: &[(&str, &str)],
        body: Value,
    ) -> Self {
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        let headers = headers
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        self.inner.routes.lock().push((
            method,
            url.into(),
            FakeAnswer::Respond(status, headers, bytes),
        ));
        self
    }

    /// Answer with these bytes and headers: a download.
    pub fn on_bytes(
        self,
        method: Method,
        url: impl Into<String>,
        status: u16,
        headers: &[(&str, &str)],
        bytes: impl Into<Vec<u8>>,
    ) -> Self {
        let headers = headers
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        self.inner.routes.lock().push((
            method,
            url.into(),
            FakeAnswer::Respond(status, headers, bytes.into()),
        ));
        self
    }

    /// Answer a `GET` with a file: `bytes`, named `file_name` in
    /// `Content-Disposition`.
    pub fn get_bytes(
        self,
        url: impl Into<String>,
        status: u16,
        bytes: impl Into<Vec<u8>>,
        file_name: &str,
    ) -> Self {
        let disposition = format!("attachment; filename=\"{}\"", file_name.replace('"', ""));
        self.on_bytes(
            Method::Get,
            url,
            status,
            &[
                ("content-type", "application/octet-stream"),
                ("content-disposition", &disposition),
            ],
            bytes,
        )
    }

    /// Answer `method url` (a trailing `*` matches any rest) only after
    /// `wait`, as a slow server does: what happens meanwhile can be seen.
    pub fn slow(self, method: Method, url: impl Into<String>, wait: std::time::Duration) -> Self {
        self.inner.delays.lock().push((method, url.into(), wait));
        self
    }

    fn delay_for(&self, method: Method, url: &Url) -> Option<std::time::Duration> {
        let bare = without_query(url.as_str()).to_owned();
        self.inner
            .delays
            .lock()
            .iter()
            .rev()
            .find(|(m, pattern, _)| {
                *m == method
                    && match pattern.strip_suffix('*') {
                        Some(prefix) => bare.starts_with(prefix),
                        None => bare == pattern.as_str(),
                    }
            })
            .map(|(_, _, wait)| *wait)
    }

    /// No answer at all, as when offline.
    pub fn unreachable(self, method: Method, url: impl Into<String>) -> Self {
        self.inner
            .routes
            .lock()
            .push((method, url.into(), FakeAnswer::Unreachable));
        self
    }

    pub fn get(self, url: impl Into<String>, status: u16, body: Value) -> Self {
        self.on(Method::Get, url, status, body)
    }

    pub fn post(self, url: impl Into<String>, status: u16, body: Value) -> Self {
        self.on(Method::Post, url, status, body)
    }

    pub fn put(self, url: impl Into<String>, status: u16, body: Value) -> Self {
        self.on(Method::Put, url, status, body)
    }

    pub fn patch(self, url: impl Into<String>, status: u16, body: Value) -> Self {
        self.on(Method::Patch, url, status, body)
    }

    pub fn delete(self, url: impl Into<String>, status: u16, body: Value) -> Self {
        self.on(Method::Delete, url, status, body)
    }

    /// Every request so far, in order.
    pub fn sent(&self) -> Vec<Sent> {
        self.inner.sent.lock().clone()
    }

    /// The requests to `method url` (the query ignored).
    pub fn sent_to(&self, method: &str, url: &str) -> Vec<Sent> {
        self.sent()
            .into_iter()
            .filter(|s| s.method == method && without_query(&s.url) == url)
            .collect()
    }

    /// # Panics
    /// When nothing was sent to `method url`.
    pub fn assert_sent(&self, method: &str, url: &str) -> Sent {
        self.sent_to(method, url)
            .pop()
            .unwrap_or_else(|| panic!("no {method} {url} was sent; sent: {:?}", self.urls()))
    }

    /// # Panics
    /// When something was sent to `method url`.
    pub fn assert_not_sent(&self, method: &str, url: &str) {
        assert!(
            self.sent_to(method, url).is_empty(),
            "{method} {url} was sent"
        );
    }

    fn urls(&self) -> Vec<String> {
        self.sent()
            .iter()
            .map(|s| format!("{} {}", s.method, s.url))
            .collect()
    }

    fn answer(&self, request: &Request, url: &Url) -> Result<Response, HttpError> {
        let mut headers: Vec<(String, String)> = request
            .sent_headers()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let mut parts = Vec::new();
        for part in &request.parts {
            let bytes = match &part.body {
                PartBody::Text(text) => text.clone().into_bytes(),
                PartBody::Bytes(bytes) => bytes.clone(),
                PartBody::File(path) => std::fs::read(path).map_err(|e| {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    HttpError::File(format!("{name}: {e}"))
                })?,
            };
            parts.push(SentPart {
                name: part.name.clone(),
                file_name: part.file_name.clone(),
                content_type: part.content_type.clone(),
                bytes,
            });
        }
        if !parts.is_empty() {
            headers.push((
                "Content-Type".to_owned(),
                "multipart/form-data; boundary=fake".to_owned(),
            ));
        }
        // What was attached counts as sent, at once.
        let attached: u64 = parts
            .iter()
            .filter(|p| p.file_name.is_some())
            .map(|p| p.bytes.len() as u64)
            .sum();
        if attached > 0 {
            if let Some(report) = &request.on_progress {
                report(Progress {
                    done: attached,
                    total: Some(attached),
                });
            }
        }
        self.inner.sent.lock().push(Sent {
            method: request.method.as_str(),
            url: url.to_string(),
            headers,
            body: request
                .body
                .as_ref()
                .and_then(|b| serde_json::from_slice(b).ok()),
            parts,
        });
        let bare = without_query(url.as_str());
        let answer = self
            .inner
            .routes
            .lock()
            .iter()
            .rev()
            .find(|(method, pattern, _)| {
                *method == request.method
                    && match pattern.strip_suffix('*') {
                        Some(prefix) => bare.starts_with(prefix),
                        None => bare == pattern.as_str(),
                    }
            })
            .map(|(_, _, answer)| answer.clone());
        match answer {
            Some(FakeAnswer::Respond(status, headers, body)) => Ok(Response {
                status,
                headers,
                body,
                stale_since: None,
                saved: None,
                transferred: None,
            }),
            Some(FakeAnswer::Unreachable) => Err(HttpError::Unreachable(
                "the fake answered with no answer".into(),
            )),
            None => Err(HttpError::Unreachable(format!(
                "HttpFake has no answer for {} {bare}",
                request.method.as_str()
            ))),
        }
    }
}

fn without_query(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_https_except_to_loopback() {
        let ok = |u: &str| secure(&Url::parse(u).unwrap());
        assert!(ok("https://example.com/x"));
        assert!(ok("http://localhost:8000/x"));
        assert!(ok("http://127.0.0.1/x"));
        assert!(ok("http://[::1]:9000/x"));
        assert!(!ok("http://example.com/x"));
        assert!(!ok("http://127.0.0.1.example.com/x"));
        assert!(!ok("ftp://localhost/x"));
    }

    #[test]
    fn queries_flatten_as_laravel_reads_them() {
        let mut out = Vec::new();
        flatten_query(
            &json!({ "search": "ada", "page": 2, "done": true, "none": null, "ids": [1, 2] }),
            &mut out,
        )
        .unwrap();
        out.sort();
        assert_eq!(
            out,
            [
                ("done".into(), "1".into()),
                ("ids[]".into(), "1".into()),
                ("ids[]".into(), "2".into()),
                ("page".into(), "2".into()),
                ("search".into(), "ada".into()),
            ]
        );
        let mut pairs = Vec::new();
        flatten_query(&json!([["base", "NOK"]]), &mut pairs).unwrap();
        assert_eq!(pairs, [("base".into(), "NOK".into())]);
        assert!(flatten_query(&json!("text"), &mut Vec::new()).is_err());
    }

    #[test]
    fn nested_queries_go_as_php_reads_them() {
        let mut out = Vec::new();
        flatten_query(
            &json!({
                "search": "ada",
                "filters": {
                    "status": ["open", "overdue"],
                    "amount": { "min": 10000, "max": null },
                    "due": { "from": "2026-11-01", "to": "2026-11-30" },
                    "active": [true],
                    "none": [],
                    "empty": {}
                },
                "rows": [{ "id": 1 }, { "id": 2 }]
            }),
            &mut out,
        )
        .unwrap();
        // A list keeps its order; the keys of a map go as serde_json has them.
        out.sort();
        assert_eq!(
            out,
            [
                ("filters[active][]".to_string(), "1".to_string()),
                ("filters[amount][min]".into(), "10000".into()),
                ("filters[due][from]".into(), "2026-11-01".into()),
                ("filters[due][to]".into(), "2026-11-30".into()),
                ("filters[status][]".into(), "open".into()),
                ("filters[status][]".into(), "overdue".into()),
                ("rows[0][id]".into(), "1".into()),
                ("rows[1][id]".into(), "2".into()),
                ("search".into(), "ada".into()),
            ]
        );
    }

    #[test]
    fn idempotent_methods() {
        assert!(
            Method::Get.idempotent() && Method::Put.idempotent() && Method::Delete.idempotent()
        );
        assert!(!Method::Post.idempotent() && !Method::Patch.idempotent());
    }
}
