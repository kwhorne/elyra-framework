# Comments

A record's comments ([RFC 0092](../proposals/0092-comments-on-a-record.md)):
the conversation beside its history, oldest first. A comment is plain
text with `@mentions`; over Laravel, a mention notifies the person
mentioned, and a comment posted elsewhere shows at once.

<!-- example: comments/basic -->
```svelte
<script>
  import { Comments } from "@elyra/ui";

  const now = Math.floor(Date.now() / 1000);
  const ada = { id: "7", name: "Ada" };
  const grace = { id: "9", name: "Grace Hopper" };
  let kept = [
    { id: 2, at: now - 600, author: grace, body: "Done, the address is right. https://example.com/map", mentions: [], edited_at: null },
    { id: 1, at: now - 3 * 3600, author: ada, body: "@[Grace Hopper](9), can you check the address before we send this?", mentions: [grace], edited_at: null },
  ];

  // In an app, the commands: `api.invoices_comments(id, before)`, `api.invoices_comment(id, body)`, …
  const of = async (before) => (before === null ? kept : []);
  const onpost = async (body) => {
    const comment = { id: kept.length + 1, at: Math.floor(Date.now() / 1000), author: ada, body, mentions: [], edited_at: null };
    kept = [comment, ...kept];
    return comment;
  };
  const onedit = async (comment, body) => ({ ...comment, body, edited_at: Math.floor(Date.now() / 1000) });
  const ondelete = async () => {};
  const people = async (search) => [ada, grace].filter((p) => p.name.toLowerCase().startsWith(search.toLowerCase()));
</script>

<Comments {of} {onpost} {onedit} {ondelete} {people} me="7" />
```

- **The list** reads down, oldest first; *Earlier comments* fetches the
  page before, `of(firstId)`. Each says who, when ("2 hours ago", the
  exact time in its tooltip) and whether it was edited.
- **Writing:** `@` opens a list of people from `people(search)`; ↑/↓ and
  Enter (or Tab) pick one, and the mention is stored as `@[name](id)`,
  shown as `@name`. Backspace takes a mention whole. ⌘Enter (Ctrl+Enter)
  posts.
- **Plain text:** a link is made clickable; nothing else is markup.
- **One's own** (`me`, the signed-in user's id) has *Edit* and *Delete*;
  a delete asks first. Others' have none.
- **Sending:** a comment shows as *Sending…* until `onpost` answers; if
  it fails, its text is back in the box and the error is said.
- **Offline** ([RFC 0093](../proposals/0093-comments-everywhere.md)):
  over Laravel, a write the network didn't take answers kind `queued`
  and waits in the outbox. `queued` is the outbox's writes for these
  comments (`$outbox` from `@elyra/runtime`, filtered by their path): a
  post shows as *Waiting to be sent*, an edit its new text, a delete
  hides the comment, and none of them can be changed meanwhile. When one
  is sent, the newest page is read again; one the server refused says
  why, and the outbox drawer retries or drops it.
- **Live:** `channel` (the record's private channel, `invoices.12`) hears
  `ElyraComment` events from `Route::elyraComments()`: a comment posted,
  changed or deleted on the web or another desktop. Locally, `watch` the
  comments' live query instead.
- **In the history:** `<History comments={list}>` puts them among the
  changes, by time ([History](history.md)).

## Accessibility

- A `<section>` named "Comments", the comments an ordered list; each time
  a `<time>` with its `datetime`.
- The box is a labelled `textarea`; the people are a `listbox`, the one
  Enter picks `aria-selected`.

## API

### Comments

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `(before: number \| null) => Promise<Comment[]>` | — | A page of comments, newest first: `{p}_comments(id, before)`. |
| `onpost` | `(body: string) => Promise<Comment>` | — | Posts one: `{p}_comment(id, body)`. Without it, no box. |
| `onedit` | `(comment: Comment, body: string) => Promise<Comment>` | — | Changes one's own: `{p}_comment_edit(id, comment.id, body)`. |
| `ondelete` | `(comment: Comment) => Promise<void>` | — | Deletes one's own: `{p}_comment_delete(id, comment.id)`. |
| `people` | `(search: string) => Promise<{ id, name }[]>` | — | Who may be mentioned. Without it, `@` is just text. |
| `me` | `string \| number \| null` | — | The signed-in user's id: their comments have *Edit* and *Delete*. `null` in an app without sign-in: the app's own comments are. |
| `channel` | `string` | — | The record's private channel, to hear comments posted elsewhere. |
| `watch` | `unknown` | — | Reads the newest page again whenever it changes. |
| `queued` | `OutboxItem[]` | `[]` | The outbox's writes for these comments, saved offline: `POST …/comments`, `PATCH` and `DELETE …/comments/{id}`. |
| `pageSize` | `number` | `25` | A page's size: a page as long as this has more before it. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<section>`.
