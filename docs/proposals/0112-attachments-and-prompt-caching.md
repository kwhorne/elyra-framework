# RFC 0112 — Attachments and prompt caching in the AI SDK

**Status:** implemented (2026-12-24) · **Target:** 0.74.0 · builds on [AI SDK](../ai.md), [RFC 0011](0011-in-app-assistant.md), [RFC 0048](0048-more-providers.md) · see [Decisions](#decisions)

## Summary

A prompt can carry files, and a provider can be asked to keep the start of
a prompt so the next one is cheaper:

```rust
let answer = ai.chat()
    .instructions("You read contracts.")
    .attach(Attachment::from_path(&file))          // a ChosenFile, or a path
    .cache_prompt(PromptCache::FiveMinutes)
    .prompt("When can it be terminated?")
    .await?;

answer.usage().cache_read_tokens;                  // what the second question saves
```

- **`Attachment`** is an image, a PDF or a text file, from a path, from
  bytes or by URL. It goes on a prompt, or on a `Message` of a conversation.
- **`cache_prompt`** marks a request to Claude where the next one will
  start the same. OpenAI caches by itself.
- **`Usage`** tells what was read from the cache and written to it, and
  `input_tokens` is always the whole prompt.

## Motivation

A desktop app has the user's files. Asking a model about one meant reading
the text out of it first, and a scanned invoice has none. Laravel Rust's AI
SDK takes attachments, and it was the first thing missing beside it.

Asking several questions about one file sends the file each time, and a tool
loop sends the whole conversation each step. Claude reads what it has kept
for a fraction of the price, but only when the request says where.

## Decisions

- **The content says what a file is, not its extension.** A `.dat` that is
  a PNG is sent as one. A Word file is a zip, so it's refused with what to
  do instead. `.content_type(..)` overrides.
- **Everything is read and checked before anything is asked**, in the order
  it was attached. `Error::Attachment` names the file. A provider that
  doesn't take the kind (a PDF at Groq) is `Error::Unsupported`, and
  failover goes on to the next one.
- **The name is sent, never the path.**
- **JSON never names a file to read.** A kept conversation has an
  attachment's bytes or URL. One from a path has to be `read()` first, and
  no path is decoded: a page could otherwise have a command send any file
  the user can read to a provider.
- **The caller says that a prompt is cached, the SDK where.** Up to three
  marks of Claude's four: the instructions (and the tools before them), the
  last attachment, and the conversation as it grows. A lone question isn't
  marked itself, since nothing goes on from it and a write costs more than a
  plain read. Laravel Rust has one switch for the instructions and one for
  the tools. One is enough here: the tools come before the instructions, so
  a mark on the latter keeps both.
- **Off unless asked for.** A prompt that never comes again costs more with
  it.
- **`input_tokens` is the whole prompt.** Claude's own `input_tokens` leaves
  out what was read from the cache and written to it. Passed on as it is, a
  `token_budget` would stop counting most of a cached conversation, and so
  would `AssistantUsed` on the server. OpenAI's count is the whole already.

## Not in this RFC

- The Files API: a file uploaded once and named by its id. It leaves the
  file at the provider until it's deleted.
- Citations into an attached document.
- Attachments in the app's assistant (`App::assistant`). Caching there came
  after this RFC: `Assistant::cache_prompt`, on for five minutes unless the
  app says otherwise, since an assistant sends its tools and the whole
  conversation again at each step.
