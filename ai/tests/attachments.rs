//! Files sent with a prompt: what each provider is sent, what's refused
//! before anything is asked, and how one is kept.

mod common;

use common::{server, Answer};
use elyra_ai::{
    json, Agent, Ai, AiFake, Attachment, Error, Message, Provider, StreamChunk, Value, WebSearch,
};

/// "PNG", "%PDF" and the like: enough to be told apart by.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n....";
const PDF: &[u8] = b"%PDF-1.7 ....";
const PNG_64: &str = "iVBORw0KGgouLi4u";
const PDF_64: &str = "JVBERi0xLjcgLi4uLg==";

/// A folder of this test's own, gone when it is.
struct Dir(std::path::PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("elyra-ai-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn claude(text: &str) -> Answer {
    let body = json!({
        "content": [{ "type": "text", "text": text }],
        "stop_reason": "end_turn",
        "usage": { "input_tokens": 9, "output_tokens": 2 },
    });
    (200, "application/json", body.to_string())
}

fn openai(text: &str) -> Answer {
    let body = json!({ "choices": [{ "message": { "content": text }, "finish_reason": "stop" }] });
    (200, "application/json", body.to_string())
}

fn ai(provider: Provider, url: &str) -> Ai {
    Ai::builder()
        .provider_key(provider, "key")
        .base_url(provider, url)
        .default_provider(provider)
        .text_model("m")
        .retries(0)
        .build()
}

#[tokio::test]
async fn claude_is_sent_each_file_as_its_block_before_the_text() {
    let dir = Dir::new("blocks");
    // Told by the content: this "png" is one, whatever it's called.
    let picture = dir.file("scan.dat", PNG);
    let invoice = dir.file("invoice.pdf", PDF);
    let rows = dir.file("rader.csv", "\u{feff}navn;sum\nÅse;12\n".as_bytes());
    let (url, seen) = server(vec![claude("ok")]).await;

    ai(Provider::Anthropic, &url)
        .chat()
        .attach(Attachment::from_path(&picture))
        .attach(Attachment::from_path(&invoice))
        .attach(Attachment::from_path(&rows))
        .attach(Attachment::from_url(
            "https://example.com/a.jpg",
            "image/jpg",
        ))
        .prompt("Compare them.")
        .await
        .unwrap();

    let seen = seen.lock();
    assert_eq!(
        seen[0].body["messages"][0]["content"],
        json!([
            { "type": "text", "text": "scan.dat:" },
            { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": PNG_64 } },
            { "type": "document", "title": "invoice.pdf",
              "source": { "type": "base64", "media_type": "application/pdf", "data": PDF_64 } },
            { "type": "document", "title": "rader.csv",
              "source": { "type": "text", "media_type": "text/plain", "data": "navn;sum\nÅse;12\n" } },
            { "type": "image", "source": { "type": "url", "url": "https://example.com/a.jpg" } },
            { "type": "text", "text": "Compare them." },
        ])
    );
    // The file's name is told, never where it is.
    let sent = seen[0].body.to_string();
    assert!(!sent.contains(dir.0.to_str().unwrap()), "{sent}");
}

#[tokio::test]
async fn openai_is_sent_images_files_and_text_as_its_parts() {
    let (url, seen) = server(vec![openai("ok")]).await;
    ai(Provider::OpenAI, &url)
        .chat()
        .attach(Attachment::from_bytes(PNG, "image/png"))
        .attach(Attachment::from_bytes(PDF, "application/pdf").name("invoice.pdf"))
        .attach(Attachment::from_bytes("# Notes", "Text/Markdown; charset=utf-8").name("notes.md"))
        .prompt("Compare them.")
        .await
        .unwrap();
    assert_eq!(
        seen.lock()[0].body["messages"][0]["content"],
        json!([
            { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{PNG_64}") } },
            { "type": "file", "file": { "filename": "invoice.pdf",
              "file_data": format!("data:application/pdf;base64,{PDF_64}") } },
            { "type": "text", "text": "<document name=\"notes.md\">\n# Notes\n</document>" },
            { "type": "text", "text": "Compare them." },
        ])
    );
}

#[tokio::test]
async fn openai_with_web_search_is_sent_them_in_the_responses_shape() {
    let answer = json!({
        "status": "completed",
        "output": [{ "type": "message", "content": [{ "type": "output_text", "text": "ok" }] }],
        "usage": { "input_tokens": 50, "output_tokens": 3, "input_tokens_details": { "cached_tokens": 40 } },
    });
    let (url, seen) = server(vec![(200, "application/json", answer.to_string())]).await;
    let reply = ai(Provider::OpenAI, &url)
        .chat()
        .web_search(WebSearch::new())
        .attach(Attachment::from_bytes(PNG, "image/png"))
        .attach(Attachment::from_bytes(PDF, "application/pdf"))
        .attach(Attachment::from_url(
            "https://example.com/b.pdf",
            "application/pdf",
        ))
        .prompt("Is it still so?")
        .await
        .unwrap();
    assert_eq!(
        seen.lock()[0].body["input"][0]["content"],
        json!([
            { "type": "input_image", "image_url": format!("data:image/png;base64,{PNG_64}") },
            { "type": "input_file", "filename": "document.pdf",
              "file_data": format!("data:application/pdf;base64,{PDF_64}") },
            { "type": "input_file", "file_url": "https://example.com/b.pdf" },
            { "type": "input_text", "text": "Is it still so?" },
        ])
    );
    assert_eq!(reply.usage().cache_read_tokens, 40);
    assert_eq!(reply.usage().input_tokens, 50);
}

#[tokio::test]
async fn what_a_provider_doesnt_take_goes_to_the_next_one() {
    let pdf = || Attachment::from_bytes(PDF, "application/pdf");
    let (url, seen) = server(vec![]).await;
    let err = ai(Provider::Groq, &url)
        .chat()
        .attach(pdf())
        .prompt("?")
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::Unsupported(why) if why.contains("groq")),
        "{err}"
    );
    let by_url = Attachment::from_url("https://example.com/b.pdf", "application/pdf");
    let err = ai(Provider::OpenAI, &url)
        .chat()
        .attach(by_url)
        .prompt("?")
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::Unsupported(why) if why.contains("URL")),
        "{err}"
    );
    assert!(seen.lock().is_empty(), "nothing was asked");

    let (url, seen) = server(vec![claude("read")]).await;
    let ai = Ai::builder()
        .provider_key(Provider::Groq, "key")
        .provider_key(Provider::Anthropic, "key")
        .base_url(Provider::Groq, &url)
        .base_url(Provider::Anthropic, &url)
        .text_model_for(Provider::Groq, "g")
        .retries(0)
        .build();
    let reply = ai
        .chat()
        .provider(Provider::Groq)
        .failover([Provider::Anthropic])
        .attach(pdf())
        .prompt("?")
        .await
        .unwrap();
    assert_eq!(reply.text(), "read");
    assert_eq!(seen.lock().len(), 1);
}

#[tokio::test]
async fn a_file_no_model_reads_is_refused_before_anything_is_asked() {
    let dir = Dir::new("refused");
    let fake = AiFake::new();
    let ai = Ai::fake(fake.clone());
    let cases = [
        (Attachment::from_path(dir.0.join("gone.pdf")), "gone.pdf"),
        (Attachment::from_path(&dir.0), "not a file"),
        (Attachment::from_path(dir.file("empty.txt", b"")), "empty"),
        // A Word file is a zip.
        (
            Attachment::from_path(dir.file("a.docx", b"PK\x03\x04\0\0\xff")),
            "a.docx: a model reads images",
        ),
        (
            Attachment::from_bytes(b"x".to_vec(), "audio/mpeg"),
            "a model reads images",
        ),
        (
            Attachment::from_bytes(b"\xe5se".to_vec(), "text/csv").name("latin1.csv"),
            "latin1.csv: its text isn't UTF-8",
        ),
        (
            Attachment::from_url("https://example.com/a.txt", "text/plain"),
            "by URL",
        ),
    ];
    for (attachment, why) in cases {
        let err = ai.chat().attach(attachment).prompt("?").await.unwrap_err();
        assert!(matches!(err, Error::Attachment(_)), "{err:?}");
        assert!(err.to_string().contains(why), "{err} should say {why}");
    }
    let odd = Message::assistant("Here.").attach(Attachment::from_bytes(PNG, "image/png"));
    let err = ai.chat().message(odd).prompt("?").await.unwrap_err();
    assert!(err.to_string().contains("only a user message"), "{err}");

    let mut stream = ai
        .chat()
        .attach(Attachment::from_path("/no/such"))
        .stream("?");
    assert!(matches!(
        stream.next().await,
        Some(Err(Error::Attachment(_)))
    ));
    assert!(stream.next().await.is_none());
    assert!(fake.requests().is_empty());
}

#[tokio::test]
async fn a_file_larger_than_a_request_isnt_read() {
    let dir = Dir::new("large");
    let path = dir.file("film.txt", b"");
    // Sparse: takes no room.
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(91 * 1024 * 1024)
        .unwrap();
    let err = Attachment::from_path(&path).read().await.unwrap_err();
    assert!(err.to_string().contains("91 MB is more"), "{err}");
}

struct Reader;

impl Agent for Reader {
    fn instructions(&self) -> String {
        "Read contracts.".into()
    }
    fn messages(&self) -> Vec<Message> {
        let contract = Attachment::from_bytes("Three months' notice.", "text/plain");
        vec![
            Message::user("Here it is.").attach(contract.name("contract.txt")),
            Message::assistant("Got it."),
        ]
    }
}

#[tokio::test]
async fn an_agent_a_history_and_a_stream_take_them_too() {
    let fake = AiFake::new().text("Three months.").text("Yes.");
    let ai = Ai::fake(fake.clone());
    ai.agent(&Reader)
        .attach(Attachment::from_bytes(PNG, "image/png"))
        .prompt("Notice?")
        .await
        .unwrap();
    let sent = &fake.requests()[0];
    assert_eq!(sent.system, "Read contracts.");
    assert_eq!(sent.messages[0]["content"][0]["title"], "contract.txt");
    assert_eq!(sent.messages[1]["content"], "Got it.");
    assert_eq!(sent.messages[2]["content"][0]["type"], "image");

    let mut stream = ai
        .chat()
        .attach(Attachment::from_bytes(PDF, "application/pdf"))
        .stream("Signed?");
    let mut text = String::new();
    while let Some(chunk) = stream.next().await {
        if let StreamChunk::Delta(piece) = chunk.unwrap() {
            text.push_str(&piece);
        }
    }
    assert_eq!(text, "Yes.");
    assert_eq!(
        fake.requests()[1].messages[0]["content"][0]["type"],
        "document"
    );
}

#[tokio::test]
async fn a_cached_answer_is_only_given_for_the_same_file() {
    let fake = AiFake::new().text("one").text("two");
    let ai = Ai::builder().fake(fake.clone()).cache(true).build();
    let ask = |text: &'static str| {
        let file = Attachment::from_bytes(text, "text/plain");
        let ai = ai.clone();
        async move {
            let reply = ai.chat().attach(file).prompt("Sum?").await.unwrap();
            reply.text().to_owned()
        }
    };
    assert_eq!(ask("1 + 0").await, "one");
    assert_eq!(ask("1 + 0").await, "one");
    assert_eq!(ask("1 + 1").await, "two");
    assert!(fake.is_spent());
}

#[tokio::test]
async fn a_kept_conversation_has_the_bytes_and_no_path_is_read_back() {
    let dir = Dir::new("kept");
    let file = Attachment::from_path(dir.file("a.txt", b"hei"));
    let unread = Message::user("?").attach(file.clone());
    let err = serde_json::to_string(&unread).unwrap_err();
    assert!(err.to_string().contains("read().await"), "{err}");

    let kept = Message::user("?").attach(file.read().await.unwrap());
    let text = serde_json::to_string(&kept).unwrap();
    assert!(!text.contains(dir.0.to_str().unwrap()), "{text}");
    let back: Message = serde_json::from_str(&text).unwrap();
    assert_eq!(back.attachments, kept.attachments);

    // A message from before attachments, and one that names a file to send.
    let old: Message = serde_json::from_str(r#"{"role":"user","content":"hei"}"#).unwrap();
    assert!(old.attachments.is_empty());
    assert_eq!(
        serde_json::to_value(&old).unwrap(),
        json!({ "role": "user", "content": "hei" })
    );
    let sly: std::result::Result<Attachment, _> = serde_json::from_value::<Attachment>(
        json!({ "media_type": "text/plain", "path": "/etc/passwd" }) as Value,
    );
    assert!(sly.is_err());
}

#[test]
fn an_attachments_bytes_stay_out_of_the_log() {
    let secret = Attachment::from_bytes("the salary list", "text/plain").name("pay.txt");
    let shown = format!("{:?}", Message::user("?").attach(secret));
    assert!(shown.contains("pay.txt") && shown.contains("15"), "{shown}");
    assert!(!shown.contains("salary"), "{shown}");
}
