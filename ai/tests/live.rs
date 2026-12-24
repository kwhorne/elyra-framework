//! Live provider tests. Skipped unless `ELYRA_AI_LIVE=1` and the relevant API
//! key is set — these make real (paid) API calls.

use elyra_ai::{Ai, Attachment, JsonSchema, PromptCache, Provider};

fn live() -> bool {
    std::env::var("ELYRA_AI_LIVE").is_ok()
}

/// Whether `var` is set to something: CI passes an unset secret as "".
fn set(var: &str) -> bool {
    std::env::var(var).is_ok_and(|v| !v.is_empty())
}

#[tokio::test]
async fn anthropic_chat_roundtrip() {
    if !live() || !set("ANTHROPIC_API_KEY") {
        eprintln!("skipping: set ELYRA_AI_LIVE=1 and ANTHROPIC_API_KEY");
        return;
    }
    let ai = Ai::from_env();
    let resp = ai
        .chat()
        .provider(Provider::Anthropic)
        .instructions("You reply with a single word.")
        .prompt("Say hello")
        .await
        .expect("chat");
    assert!(!resp.text().is_empty());
}

#[derive(serde::Deserialize, JsonSchema)]
struct Sentiment {
    label: String,
    #[allow(dead_code)]
    score: i32,
}

#[tokio::test]
async fn openai_structured_output() {
    if !live() || !set("OPENAI_API_KEY") {
        eprintln!("skipping: set ELYRA_AI_LIVE=1 and OPENAI_API_KEY");
        return;
    }
    let ai = Ai::from_env();
    let s: Sentiment = ai
        .chat()
        .provider(Provider::OpenAI)
        .instructions("Classify sentiment as positive/negative/neutral.")
        .prompt_as("I love this framework!")
        .await
        .expect("structured");
    assert!(!s.label.is_empty());
}

#[derive(serde::Deserialize, JsonSchema)]
struct Mood {
    label: String,
    score: u8,
}

#[tokio::test]
async fn anthropic_structured_output() {
    if !live() || !set("ANTHROPIC_API_KEY") {
        eprintln!("skipping: set ELYRA_AI_LIVE=1 and ANTHROPIC_API_KEY");
        return;
    }
    let ai = Ai::from_env();
    let mood: Mood = ai
        .chat()
        .provider(Provider::Anthropic)
        .instructions("Classify the sentiment: positive, negative or neutral, scored 1-10.")
        .prompt_as("I love building with Elyra!")
        .await
        .expect("structured output");
    assert!(!mood.label.is_empty());
    assert!(mood.score <= 10);
}

/// One chat per OpenAI-shaped provider (RFC 0048) that has its key (Ollama:
/// none) and a model set: `GEMINI_MODEL`, `GROQ_MODEL`, … — they have no
/// default model.
#[tokio::test]
async fn every_openai_shaped_provider_with_a_key_and_a_model() {
    if !live() {
        eprintln!("skipping: set ELYRA_AI_LIVE=1, a provider's key and its *_MODEL");
        return;
    }
    let ai = Ai::from_env();
    for provider in &Provider::ALL[2..] {
        let model_var = format!("{}_MODEL", provider.as_str().to_uppercase());
        let Some(model) = std::env::var(&model_var).ok().filter(|m| !m.is_empty()) else {
            eprintln!("skipping {}: set {model_var}", provider.as_str());
            continue;
        };
        if provider.needs_key() && !set(provider.env_key()) {
            eprintln!("skipping {}: set {}", provider.as_str(), provider.env_key());
            continue;
        }
        let resp = ai
            .chat()
            .provider(*provider)
            .model(model)
            .instructions("You reply with a single word.")
            .prompt("Say hello")
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", provider.as_str()));
        assert!(!resp.text().is_empty(), "{}", provider.as_str());
    }
}

/// Web search on OpenAI, through the Responses API (RFC 0049).
#[tokio::test]
async fn openai_web_search() {
    if !live() || !set("OPENAI_API_KEY") {
        eprintln!("skipping: set ELYRA_AI_LIVE=1 and OPENAI_API_KEY");
        return;
    }
    let ai = Ai::from_env();
    let resp = ai
        .chat()
        .provider(Provider::OpenAI)
        .web_search(elyra_ai::WebSearch::new().allow(["rust-lang.org"]))
        // Norwegian, so letters past ASCII come before the citations.
        .prompt("Hva er den nyeste stabile Rust-versjonen? Svar på norsk, med kilde.")
        .await
        .expect("web search");
    assert!(!resp.text().is_empty());
    citations_fit(&resp);
}

/// Web search on Anthropic, with its citations (RFC 0051).
#[tokio::test]
async fn anthropic_web_search() {
    if !live() || !set("ANTHROPIC_API_KEY") {
        eprintln!("skipping: set ELYRA_AI_LIVE=1 and ANTHROPIC_API_KEY");
        return;
    }
    let resp = Ai::from_env()
        .chat()
        .provider(Provider::Anthropic)
        .web_search(elyra_ai::WebSearch::new().max(2).allow(["rust-lang.org"]))
        .prompt("Hva er den nyeste stabile Rust-versjonen? Svar på norsk, med kilde.")
        .await
        .expect("web search");
    citations_fit(&resp);
}

/// Every citation's span slices the text: what settles how OpenAI counts
/// its indices (RFC 0051, open question 2). Prints them to look at.
fn citations_fit(resp: &elyra_ai::Response) {
    eprintln!("{}", resp.text());
    for c in resp.citations() {
        let words = resp
            .text()
            .get(c.span.clone())
            .unwrap_or_else(|| panic!("{:?} doesn't slice the text", c.span));
        eprintln!("  [{words}] {} {:?}", c.url, c.title);
    }
}

/// A file, asked about twice: read, and the second time from Claude's prompt
/// cache (RFC 0112).
#[tokio::test]
async fn anthropic_attachment_kept_in_the_prompt_cache() {
    if !live() || !set("ANTHROPIC_API_KEY") {
        eprintln!("skipping: set ELYRA_AI_LIVE=1 and ANTHROPIC_API_KEY");
        return;
    }
    let ai = Ai::from_env();
    // Long enough to be kept, and new each run.
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let mut rows = format!("run;{run}\nitem;price\n");
    for i in 0..600 {
        rows.push_str(&format!("part {i};{}\n", i * 3));
    }
    let file = Attachment::from_bytes(rows, "text/csv").name("prices.csv");
    let mut read = Vec::new();
    for (part, price) in [(7, "21"), (40, "120")] {
        let reply = ai
            .chat()
            .provider(Provider::Anthropic)
            .instructions("Answer with the number alone.")
            .attach(file.clone())
            .cache_prompt(PromptCache::FiveMinutes)
            .prompt(format!("The price of part {part}?"))
            .await
            .expect("attachment");
        assert!(reply.text().contains(price), "{}", reply.text());
        read.push(reply.usage());
    }
    assert!(read[0].cache_write_tokens > 0, "{read:?}");
    assert!(read[1].cache_read_tokens > 0, "{read:?}");
}

/// 64 by 64 pixels of red.
const RED: &[u8] =
    b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x40\x00\x00\
    \x00\x40\x08\x02\x00\x00\x00\x25\x0b\xe6\x89\x00\x00\x00\x4b\x49\x44\x41\x54\x78\xda\xed\
    \xcf\x41\x09\x00\x00\x08\x00\xb1\xeb\x5f\x5a\x23\xf8\x16\x06\x2b\xb0\xa6\x5e\x4b\x40\x40\
    \x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\
    \x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\x40\
    \xe0\xb2\xa9\xdc\xf0\xe2\x60\xe8\xb9\xf7\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

/// A picture on both labs.
#[tokio::test]
async fn a_picture_is_seen() {
    for provider in [Provider::Anthropic, Provider::OpenAI] {
        if !live() || !set(provider.env_key()) {
            eprintln!("skipping: set ELYRA_AI_LIVE=1 and {}", provider.env_key());
            continue;
        }
        let reply = Ai::from_env()
            .chat()
            .provider(provider)
            .attach(Attachment::from_bytes(RED, "image/png"))
            .prompt("Which colour fills this picture? One word, in English.")
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", provider.as_str()));
        assert!(
            reply.text().to_lowercase().contains("red"),
            "{}: {}",
            provider.as_str(),
            reply.text()
        );
    }
}
