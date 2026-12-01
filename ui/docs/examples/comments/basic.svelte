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
