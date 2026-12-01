# RFC 0103 — Act from the notification: *Approve* in the OS's notice

**Status:** implemented (2026-12-01) · **Target:** 0.70.0 · builds on [RFC 0008](0008-laravel-notifications.md), [RFC 0097](0097-approvals.md), [RFC 0100](0100-approve-from-where-you-are.md) and [RFC 0102](0102-teams.md) · see [Decisions](#decisions)

## Summary

"Ada asks you to approve invoice 2041" arrives as a notice in the OS. To
approve it, the user clicks it, the app comes forward, the invoice
opens, they press *Approve*. The OS's notice could have had the button.

This RFC lets a notice carry the app's actions:

```rust
App::new().notification_actions(
    NotificationActions::new()
        .on("approval", "approve", "Approve", |ctx, notice| async move {
            invoices_approve(ctx, notice.record()?).await.map(|_| ())
        }),
)
```

- **The app says which actions a kind of notice has,** in Rust: the
  server's data names the kind (`action: "approval"`) and the record, and
  never a command. A notice of a kind with no actions is as today.
- **Pressed in the OS,** the action runs as the signed-in user, in the
  background, without the app coming forward; a failure is a notice of
  its own ("Couldn't approve invoice 2041: someone approved it already").
- **Where the OS offers buttons:** macOS and Linux; on Windows, and
  wherever there are none, the click opens the record, as today.
- **Generated:** `make:resource --backend --approval` registers *Approve*
  for its notices; `make:resource` with a team field, *Take it*
  (RFC 0102) is a click, not a button.

## Motivation

- **The notice is where the work arrives.** An approver who gets ten a
  day shouldn't switch to the app ten times for a yes.
- **It's a desktop app's edge over the web:** the browser's notices are
  the site's to style and can't run the app's code when it's closed; the
  shell's can.
- **The rules are the server's already** (RFC 0097, 0100): a button is
  one more caller of the same route, with the same answer when it's too
  late.

## Current state (0.70)

- Laravel's notices reach the desktop (RFC 0008), are shown in the OS
  with a title, a body and a click that opens their `url` in the app.
- `notify-rust` shows them; on Linux it already adds a `default` action
  for the click.

## Design

### In Rust

- **`NotificationActions`:** `on(kind, id, label, handler)`; `kind`
  matches the notice's `data.action` (or its `type`); `handler(ctx,
  notice)` is async and gets the notice (`record()`, `model()`, the
  data).
- **Shown with the notice:** its registered actions become the OS's
  buttons, in order, at most two (what macOS shows without a menu).
- **Pressed:** the handler runs in the app's runtime as the user who's
  signed in; the notice is marked read; nothing comes forward. A handler's
  error is shown as a notice of its own, its click opening the record.
- **Not for a notice of another user** (a stale one after switching
  accounts, RFC 0031): the button does nothing and the click opens the
  app.

### rata

- **`--approval`** adds `src/resources/{module}/notices.rs` with *Approve*
  for `approval` notices of the model, through `{p}_approve`, and prints
  the line to add to `App::new()`.

### Words

`couldnt(action, title)` ("Couldn't :action :title"), and the labels the
app gives.

## Implementation plan

1. `elyra`: `NotificationActions`, the shell showing them and running
   the handler; `notifier`'s fake records the buttons and presses one.
   Tests with the fake notifier and a `HttpFake` backend.
2. `ratatosk`: `notices.rs` for `--approval`; tests and the smoke.
3. Docs: `notifications.md`, `resources.md`, CHANGELOG.

## Open questions

1. **Actions from the server's data, or only the app's?**
   *Recommendation:* only the app's, registered in Rust, picked by the
   notice's kind. A server (or whoever can write a notice's data) naming
   commands to run on the desktop is a door the framework mustn't open.
2. **Decline from the notice, with a reason?** *Recommendation:* not in
   this RFC. A reason needs text; macOS has a reply field, Linux and
   Windows don't, and a decline without one is refused (RFC 0097).
   Decline opens the record.
3. **Windows?** *Recommendation:* the click only, as today, until the
   toast's buttons can be had without a COM activator of our own;
   noted, not faked.
4. **Does the app come forward after *Approve*?** *Recommendation:* no:
   the point is not to. Its lists follow (RFC 0005), and a failure is
   said in a notice.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **Only the app's actions,** registered in Rust and picked by the
   notice's kind; the server's data never names a command.
2. **No decline from the notice;** it opens the record.
3. **Windows has the click only,** until its toast's buttons can be had
   without a COM activator of our own.
4. **The app doesn't come forward** after an action; a failure is a
   notice of its own.

## As built

As designed, with these differences:

- **A kind is the notice's, or one model's of it:** `approval:invoices`
  matches only an invoice's approval notice, so two resources' *Approve*
  don't both show; `approval` matches all of them. The kind is the data's
  `action`, else the notice's `type`.
- **The handler** is `Fn(Ctx, Notification) -> Future<Result<()>>`; a
  generated one calls the command's `run` (`invoices_approve::run(ctx,
  notice.record_id()?)`). `Notification` gained `record()`, `record_id()`,
  `model()` and `action_kind()`.
- **`Notifier`** gained `show_with(shown, buttons, on)`, the answer a
  `Response` (`Clicked` or `Pressed(id)`), and `show` is it with no
  buttons; macOS answers with a button's label, which is matched too. Its
  fake has `buttons(index)` and `press(index, id)`.
- **A notice for nobody:** when nobody is signed in at the press, nothing
  runs. A notice for another user than the one signed in can't be told
  apart yet (a notice carries no user); a switch of account (RFC 0031)
  signs the first out, and the server refuses what isn't theirs.
- **The failure's notice** is "Couldn't approve", with the first's title
  and the server's reason; it isn't read, and its click opens the first.
- **`make:resource --backend --approval`** writes `{p}_notices(actions)`
  in the commands (re-exported by the resource), and prints
  `.notification_actions(resources::{module}::{p}_notices(NotificationActions::new()))`.
- **Tested** in `framework/tests/notification_actions.rs` (the button on
  an approval's notice and none on another kind's, pressed: approved
  through the backend and read, nothing brought forward, answered once;
  a 409: the failure's notice, not read, its click opening the record;
  at most two buttons, one model's own), the notifications' and the
  reminders' tests unchanged, and by `make:resource --backend --approval`
  in the smoke (its `{p}_notices` compiled).

## Not in this RFC

- Text replies (*Decline* with a reason, a comment from the notice).
- Actions on local notices (reminders, RFC 0095): a later RFC, with
  *Snooze* as the first.
- Actions from the web's notices.

## Alternatives considered

- **The server's data lists the buttons and their routes:** simplest to
  write, and a way for anyone who can write a notice to make the desktop
  call anything as the user.
- **A deep link per button** (`elyra://approve/2041`): the app comes
  forward for each, which is what this RFC is meant to save.
