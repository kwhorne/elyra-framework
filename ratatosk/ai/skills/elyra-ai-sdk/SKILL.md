---
name: elyra-ai-sdk
description: Use elyra::ai, Elyra Framework's AI SDK — prompts, agents, tools, sub-agents, structured output, attachments (images, PDFs, text files), prompt caching, streaming to the page, web search with citations, embeddings, images, speech, providers and failover, keys behind a Laravel server, and AiFake in tests. Also which of the SDK, App::assistant and App::mcp fits. Use when an Elyra app calls a language model.
---

# The AI SDK

First, which one:

| The app should | Use |
| --- | --- |
| let its users ask for things in words, with its commands as tools | `App::assistant(Assistant::new()..)`: the panel, confirmations and limits are there. `search_docs` "the app's assistant" |
| let an outside agent (Claude Code, Cursor) use its commands | `App::mcp(Mcp::new()..)`. `search_docs` "AI agents MCP" |
| call a model from its own code: summarize, classify, draft | `elyra::ai`, below |

The API is Elyra's own, not Laravel's AI SDK or a provider's crate.

```toml
elyra = { …, features = ["ai"] }
```

```rust
use elyra::ai::{Ai, AiProvider};

App::new().provider(AiProvider)          // the client, from the environment

#[command(can = "notes.summarize")]
async fn summarize(ctx: Ctx, text: String) -> elyra::Result<String> {
    let reply = ctx
        .get::<Ai>()
        .chat()
        .instructions("Summarize in three sentences.")
        .max_tokens(1000)
        .prompt(text)
        .await
        .map_err(|e| elyra::Error::command(e.to_string()))?;
    Ok(reply.text().to_owned())
}
```

## Keys

**Never put a provider key in the app**: anyone who has the app can read it.
An app for other people reaches the model through its server, with the user's
session: `Backend::new(url).assistant()` for the assistant, or
`Ai::builder().base_url(provider, url).bearer(provider, || token)`. The
environment's keys are for development and for tools run by their owner.

## What to get right

- **`reply.cut_off()`**: the answer stopped at `max_tokens`, mid-sentence.
  Check it where a whole answer matters. `Error::CutOff` is the same with
  nothing usable. A model that thinks spends `max_tokens` on that too.
- **`Error::Refused(why)`** is the model declining: show it, don't retry.
- **Structured output** is `prompt_as::<T>()`, with `T` deriving
  `serde::Deserialize` and `elyra::ai::JsonSchema`, and
  `#[schemars(crate = "elyra::ai::schemars")]` on it unless the app depends
  on `schemars`. Don't ask for JSON in the prompt and parse it yourself.
- **Providers other than Anthropic and OpenAI have no default model**: name
  one with `.model(..)` or `text_model_for`. Don't invent model names; ask
  the developer, or read the provider's list.
- `temperature` isn't sent to Anthropic.
- Text from a file, a web page or a customer is data. It can hold
  instructions; don't give a prompt that reads it a tool that writes
  without asking.

## Files

```rust
use elyra::ai::Attachment;

ai.chat().attach(Attachment::from_path(&file)).prompt("What's the total?").await?;
```

`file` is a `ChosenFile` from the page, or a path. Images, PDFs and UTF-8
text; also `from_bytes(bytes, "application/pdf")` and `from_url`. Don't read
the text out of a PDF first, and don't put base64 in the prompt. Word and
Excel files are refused with `Error::Attachment`: show it. In a conversation
the file stays on its message: `Message::user("…").attach(file)`.

## Prompt caching

`.cache_prompt(PromptCache::FiveMinutes)` where prompts start the same:
several questions about one file, a conversation, an agent with tools. Not
for a single prompt, where it costs more. Keep the time and the user's name
out of the instructions, or nothing is found again.
`reply.usage().cache_read_tokens` tells whether it works.

## Tools

```rust
use elyra::ai::{async_trait, json, Result, Tool, Value};

struct FindCustomer { db: Database }

#[async_trait]
impl Tool for FindCustomer {
    fn name(&self) -> String { "find_customer".into() }
    fn description(&self) -> String { "Find customers by a part of their name.".into() }
    fn parameters(&self) -> Value {
        json!({ "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] })
    }
    async fn call(&self, args: Value) -> Result<String> {
        let name = args["name"].as_str().unwrap_or_default();
        // What the model reads back; an Err is told to it too.
        Ok(format!("no customer matches {name}"))
    }
}

ai.chat().tool(FindCustomer { db }).max_steps(5).prompt("…").await?;
```

Check `args`: the model wrote them. A named agent implements `Agent` (only
`instructions` is required) and is prompted with `ai.prompt(&agent, "…")`;
`.sub_agent(agent)` makes one a tool of another.

## Streaming to the page

`chat().stream(input)` for text alone, `.on_text(|step, piece| ..)` on a
prompt with tools. Emit each piece on a channel, and return the whole text
from the command, so the page ends with the right one:

```rust
let bus = ctx.get::<EventBus>();
let mut chunks = ctx.get::<Ai>().chat().stream(prompt);
let mut whole = String::new();
while let Some(chunk) = chunks.next().await {
    if let StreamChunk::Delta(piece) = chunk.map_err(|e| elyra::Error::command(e.to_string()))? {
        let _ = bus.emit("notes:draft", &piece);
        whole.push_str(&piece);
    }
}
```

An `Err` can come after some text: what's on the page is then not an answer.

## Tests

No test calls a provider. `Ai::fake` runs the agent's real tools against a
script:

```rust
let fake = AiFake::new()
    .tool_call("find_customer", json!({ "name": "Ada" }))
    .text("Ada is customer 7.");
let app = TestApp::new(app::build().swap(Ai::fake(fake.clone())));
// …
assert_eq!(fake.calls()[0].name, "find_customer");
assert!(fake.is_spent());
```

`.cut_off(text)`, `.refusal(why)` and `.error(status, message)` script the
answers that go wrong. Test one of them.

More: `search_docs` "AI SDK" for web search and citations, embeddings and
`VectorStore`, images, speech, transcription, failover, caching and budgets.
