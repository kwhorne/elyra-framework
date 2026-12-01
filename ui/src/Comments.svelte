<!--
  A record's comments (RFC 0092): the conversation beside its history,
  oldest first, *Earlier comments* above. `of(before)` fetches a page,
  newest first, as `{p}_comments(id, before)` answers; `onpost(body)`,
  `onedit(comment, body)` and `ondelete(comment)` write. `@` mentions
  someone from `people(search)`; ⌘Enter posts. `me` (the signed-in
  user's id) shows *Edit* and *Delete* on one's own. `channel` listens to
  the record's private channel, so a comment posted elsewhere shows at
  once; `watch` reads the newest again when it changes. `queued` (RFC
  0093) is the outbox's writes for these comments, saved offline: a post
  shows as *Waiting to be sent*, an edit its new text, a delete hides the
  comment, until each is sent.
-->
<script>
  import { tick } from "svelte";
  import { confirm, listen } from "@elyra/runtime";
  import { useAppLocale, useWords } from "./internal/words.js";
  import { mentionsOf, segments, toStored, toTyped } from "./internal/comments.js";
  import Avatar from "./Avatar.svelte";
  import Button from "./Button.svelte";
  import Spinner from "./Spinner.svelte";

  let {
    of,
    onpost = undefined,
    onedit = undefined,
    ondelete = undefined,
    people = undefined,
    me = undefined,
    channel = undefined,
    watch = undefined,
    queued = [],
    pageSize = 25,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("comments", () => labels);
  const appLocale = useAppLocale();

  /** Oldest first. */
  let list = $state.raw([]);
  let loading = $state(false);
  let more = $state(false);
  let failed = $state(null);
  /** Being sent: shown as *Sending…* until the write answers. */
  let sending = $state.raw([]);

  /** Put `incoming` (any order) into the list, by id, oldest first. */
  function merge(incoming) {
    const byId = new Map(list.map((c) => [c.id, c]));
    for (const c of incoming) byId.set(c.id, c);
    list = [...byId.values()].sort((a, b) => a.id - b.id);
  }

  async function fetchPage(before) {
    loading = true;
    failed = null;
    try {
      const answer = await of(before);
      const page = Array.isArray(answer) ? answer : (answer?.data ?? []);
      if (before === null) {
        // The newest page again: what's gone from it is gone.
        const oldest = page.at(-1)?.id ?? Infinity;
        list = list.filter((c) => c.id < oldest);
        if (list.length === 0) more = page.length >= pageSize;
      } else {
        more = page.length >= pageSize;
      }
      merge(page);
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      loading = false;
    }
  }

  let source = null;
  $effect(() => {
    if (of === source) return;
    source = of;
    list = [];
    void fetchPage(null);
  });
  let watched = false;
  $effect(() => {
    void watch;
    if (!watched) {
      watched = true;
      return;
    }
    void fetchPage(null);
  });
  // Posted, changed or deleted elsewhere: the record's channel says so.
  $effect(() => {
    if (!channel) return;
    return listen(channel, "ElyraComment", (data) => {
      const comment = data?.comment;
      if (!comment) return;
      if (data.deleted) list = list.filter((c) => c.id !== comment.id);
      else merge([comment]);
    });
  });

  // --- Saved offline (RFC 0093) ------------------------------------------

  /** The comment a queued write is for: its path's last part, if a number. */
  const target = (w) => {
    const last = String(w.path ?? "").split("?")[0].split("/").at(-1);
    return /^\d+$/.test(last) ? Number(last) : null;
  };
  const textOf = (w) => (typeof w.body?.body === "string" ? w.body.body : "");
  const waiting = $derived((queued ?? []).filter((w) => w && w.method));
  /** Posts waiting: no comment yet. */
  const waitingPosts = $derived(waiting.filter((w) => w.method === "POST"));
  /** Each comment's edit or delete waiting, by its id. */
  const waitingOn = $derived(new Map(waiting.filter((w) => w.method !== "POST" && target(w) !== null).map((w) => [target(w), w])));
  const shown = $derived(list.filter((c) => waitingOn.get(c.id)?.method !== "DELETE"));
  // A write left the outbox (sent): the newest page again, with it in place.
  let lastWaiting = [];
  $effect(() => {
    const ids = waiting.map((w) => w.id);
    const gone = lastWaiting.some((id) => !ids.includes(id));
    lastWaiting = ids;
    if (gone) void fetchPage(null);
  });
  /** Saved for later, not failed: the outbox has it. */
  const isQueued = (error) => error?.kind === "queued";

  // `me={null}`: the app's own comments, a local app without sign-in.
  const mine = (c) =>
    me === null ? !c.author : me !== undefined && c.author?.id !== undefined && c.author?.id !== null && String(c.author.id) === String(me);
  const who = (c) => c.author?.name ?? words.theApp;

  /** When, as the user reads it: "2 hours ago", or the date past a week. */
  function when(at) {
    const seconds = Math.round(Date.now() / 1000 - at);
    const rtf = new Intl.RelativeTimeFormat(appLocale(), { numeric: "auto" });
    if (seconds < 60) return rtf.format(-Math.max(seconds, 0), "second");
    if (seconds < 3600) return rtf.format(-Math.round(seconds / 60), "minute");
    if (seconds < 86400) return rtf.format(-Math.round(seconds / 3600), "hour");
    if (seconds < 7 * 86400) return rtf.format(-Math.round(seconds / 86400), "day");
    return new Date(at * 1000).toLocaleDateString(appLocale(), { dateStyle: "medium" });
  }
  const exact = (at) => new Date(at * 1000).toLocaleString(appLocale());

  // --- Writing -------------------------------------------------------------

  /** The box's text as typed ("@Grace"), the people picked into it, and the picker. */
  let draft = $state("");
  let picked = $state.raw([]);
  let box = $state(null);
  let editing = $state(null);
  let editText = $state("");
  let editPicked = $state.raw([]);
  let editBox = $state(null);
  /** The `@` being typed: where it starts, what's after it, and the people found. */
  let picker = $state(null);
  let found = $state.raw([]);
  let active = $state(0);
  let asked = 0;

  /** The `@query` right before the caret in `el`, if any. */
  function mentionAt(el) {
    const before = el.value.slice(0, el.selectionStart);
    const m = /(^|\s)@([^\s@]{0,30})$/.exec(before);
    return m ? { start: before.length - m[2].length - 1, query: m[2] } : null;
  }

  async function onInput(el, which) {
    if (!people) return;
    const at = mentionAt(el);
    if (!at) {
      picker = null;
      return;
    }
    picker = { ...at, which };
    const ticket = ++asked;
    try {
      const answer = await people(at.query);
      if (ticket !== asked) return;
      found = (Array.isArray(answer) ? answer : (answer?.data ?? [])).slice(0, 8);
      active = 0;
    } catch {
      found = [];
    }
  }

  /** Put the person picked in place of the `@query`. */
  async function pick(person) {
    const editingNow = picker?.which === "edit";
    const el = editingNow ? editBox : box;
    const text = editingNow ? editText : draft;
    const caret = el?.selectionStart ?? text.length;
    const name = String(person.name);
    const next = `${text.slice(0, picker.start)}@${name} ${text.slice(caret)}`;
    const add = (list) => (list.some((p) => String(p.id) === String(person.id)) ? list : [...list, { id: String(person.id), name }]);
    if (editingNow) {
      editText = next;
      editPicked = add(editPicked);
    } else {
      draft = next;
      picked = add(picked);
    }
    picker = null;
    found = [];
    await tick();
    const at = picker?.start ?? next.length - text.slice(caret).length;
    el?.focus();
    el?.setSelectionRange(at, at);
  }

  /** The picker's keys, ⌘Enter to send, and Backspace taking a mention whole. */
  function keys(event, which) {
    if (picker && found.length) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        active = (active + (event.key === "ArrowDown" ? 1 : found.length - 1)) % found.length;
        return;
      }
      if (event.key === "Enter" || event.key === "Tab") {
        event.preventDefault();
        void pick(found[active]);
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        picker = null;
        return;
      }
    }
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      if (which === "edit") void save();
      else void post();
      return;
    }
    if (event.key === "Escape" && which === "edit") {
      event.preventDefault();
      editing = null;
      return;
    }
    if (event.key === "Backspace") {
      const el = event.currentTarget;
      if (el.selectionStart !== el.selectionEnd) return;
      const text = which === "edit" ? editText : draft;
      const before = text.slice(0, el.selectionStart);
      for (const p of which === "edit" ? editPicked : picked) {
        const token = `@${p.name}`;
        if (before.endsWith(token)) {
          event.preventDefault();
          const next = text.slice(0, before.length - token.length) + text.slice(before.length);
          if (which === "edit") editText = next;
          else draft = next;
          const at = before.length - token.length;
          void tick().then(() => el.setSelectionRange(at, at));
          return;
        }
      }
    }
  }

  async function post() {
    const body = toStored(draft, picked).trim();
    if (!body || !onpost) return;
    const pending = { key: Date.now() + Math.random(), body };
    sending = [...sending, pending];
    draft = "";
    picked = [];
    try {
      const comment = await onpost(body);
      if (comment?.id !== undefined) merge([comment]);
    } catch (error) {
      if (isQueued(error)) return;
      failed = error?.message ?? String(error);
      // Back in the box, to try again.
      if (!draft) {
        draft = toTyped(body);
        picked = mentionsOf(body);
      }
    } finally {
      sending = sending.filter((s) => s !== pending);
    }
  }

  async function startEdit(c) {
    editing = c.id;
    editText = toTyped(c.body);
    editPicked = mentionsOf(c.body);
    await tick();
    editBox?.focus();
  }

  async function save() {
    const c = list.find((x) => x.id === editing);
    const body = toStored(editText, editPicked).trim();
    if (!c || !body) return;
    try {
      const changed = await onedit(c, body);
      merge([changed?.id !== undefined ? changed : { ...c, body, edited_at: Math.floor(Date.now() / 1000) }]);
      editing = null;
    } catch (error) {
      if (isQueued(error)) {
        editing = null;
        return;
      }
      failed = error?.message ?? String(error);
    }
  }

  async function remove(c) {
    if (!(await confirm(words.deleteAsk, { confirmLabel: words.delete, cancelLabel: words.cancel, danger: true }))) return;
    try {
      await ondelete(c);
      list = list.filter((x) => x.id !== c.id);
    } catch (error) {
      if (isQueued(error)) return;
      failed = error?.message ?? String(error);
    }
  }
</script>

{#snippet body(text)}
  {#each segments(text) as part, i (i)}
    {#if part.kind === "mention"}<span class="mention">@{part.name}</span>
    {:else if part.kind === "link"}<a href={part.href} target="_blank" rel="noreferrer">{part.text}</a>
    {:else}{part.text}{/if}
  {/each}
{/snippet}

{#snippet pickerList(which)}
  {#if picker?.which === which && found.length}
    <ul class="people" role="listbox" aria-label={words.people}>
      {#each found as person, i (person.id)}
        <li role="option" aria-selected={i === active}>
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <span class="person" onmousedown={(e) => e.preventDefault()} onclick={() => pick(person)}>
            <Avatar name={person.name} size="sm" />{person.name}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

<section class="elyra-comments {className}" aria-label={words.comments} {...rest}>
  {#if loading && list.length === 0}
    <Spinner size="sm" label={words.loading} />
  {:else if more}
    <Button size="sm" variant="ghost" onclick={() => fetchPage(list[0]?.id ?? null)}>{words.earlier}</Button>
  {/if}
  {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
  {#if !loading && shown.length === 0 && sending.length === 0 && waitingPosts.length === 0}<p class="none">{words.noComments}</p>{/if}

  <ol>
    {#each shown as c (c.id)}
      {@const later = waitingOn.get(c.id)}
      <li class:queued={later}>
        <Avatar name={who(c)} size="sm" />
        <div class="comment">
          <p class="head">
            <strong>{who(c)}</strong>
            <time datetime={new Date(c.at * 1000).toISOString()} title={exact(c.at)}>{when(c.at)}</time>
            {#if c.edited_at}<span class="edited" title={exact(c.edited_at)}>{words.edited}</span>{/if}
            {#if later}<span class="edited">{later.status === "failed" ? (later.error ?? words.queued) : words.queued}</span>{/if}
            {#if mine(c) && editing !== c.id && !later}
              {#if onedit}<Button size="sm" variant="ghost" onclick={() => startEdit(c)}>{words.edit}</Button>{/if}
              {#if ondelete}<Button size="sm" variant="ghost" onclick={() => remove(c)}>{words.delete}</Button>{/if}
            {/if}
          </p>
          {#if editing === c.id}
            <div class="box">
              <textarea
                bind:this={editBox}
                bind:value={editText}
                aria-label={words.edit}
                rows="3"
                oninput={(e) => onInput(e.currentTarget, "edit")}
                onkeydown={(e) => keys(e, "edit")}
              ></textarea>
              {@render pickerList("edit")}
              <div class="actions">
                <Button size="sm" variant="ghost" onclick={() => (editing = null)}>{words.cancel}</Button>
                <Button size="sm" onclick={save}>{words.save}</Button>
              </div>
            </div>
          {:else}
            <p class="body">{@render body(later ? textOf(later) || c.body : c.body)}</p>
          {/if}
        </div>
      </li>
    {/each}
    {#each waitingPosts as w (w.id)}
      <li class="sending" class:failed-write={w.status === "failed"}>
        <div class="comment">
          <p class="head"><span class="edited">{w.status === "failed" ? (w.error ?? words.queued) : words.queued}</span></p>
          <p class="body">{@render body(textOf(w))}</p>
        </div>
      </li>
    {/each}
    {#each sending as s (s.key)}
      <li class="sending">
        <div class="comment">
          <p class="head"><span class="edited">{words.sending}</span></p>
          <p class="body">{@render body(s.body)}</p>
        </div>
      </li>
    {/each}
  </ol>

  {#if onpost}
    <div class="box">
      <textarea
        bind:this={box}
        bind:value={draft}
        aria-label={words.write}
        placeholder={words.write}
        rows="2"
        oninput={(e) => onInput(e.currentTarget, "post")}
        onkeydown={(e) => keys(e, "post")}
      ></textarea>
      {@render pickerList("post")}
      <div class="actions">
        <Button size="sm" disabled={!draft.trim()} onclick={post}>{words.post}</Button>
      </div>
    </div>
  {/if}
</section>

<style>
  .elyra-comments { display: grid; gap: 10px; }
  .elyra-comments ol { list-style: none; margin: 0; padding: 0; display: grid; gap: 12px; }
  .elyra-comments ol > li { display: grid; grid-template-columns: auto 1fr; gap: 8px; align-items: start; }
  .elyra-comments .head { margin: 0; display: flex; flex-wrap: wrap; gap: 6px; align-items: baseline; }
  .elyra-comments time, .elyra-comments .edited, .elyra-comments .none { color: var(--elyra-muted); font-size: 0.9em; }
  .elyra-comments .body { margin: 2px 0 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .elyra-comments .mention { color: var(--elyra-accent); font-weight: 500; }
  .elyra-comments .sending { opacity: 0.6; grid-template-columns: 1fr; }
  .elyra-comments .queued .body { opacity: 0.6; }
  .elyra-comments .box { position: relative; display: grid; gap: 6px; }
  .elyra-comments textarea { width: 100%; box-sizing: border-box; font: inherit; padding: 6px 8px; border: 1px solid var(--elyra-border); border-radius: 6px; background: var(--elyra-bg); color: var(--elyra-text); resize: vertical; field-sizing: content; min-height: 2.5em; }
  .elyra-comments .actions { display: flex; justify-content: flex-end; gap: 6px; }
  .elyra-comments .people { position: absolute; top: 100%; inset-inline-start: 0; z-index: 10; list-style: none; margin: 2px 0 0; padding: 4px; min-width: 200px; background: var(--elyra-bg); border: 1px solid var(--elyra-border); border-radius: 6px; box-shadow: var(--elyra-shadow, 0 4px 12px rgb(0 0 0 / 0.15)); }
  .elyra-comments .people li[aria-selected="true"] { background: var(--elyra-hover, rgb(0 0 0 / 0.06)); border-radius: 4px; }
  .elyra-comments .person { display: flex; gap: 6px; align-items: center; padding: 4px 6px; cursor: pointer; }
  .elyra-comments .failed { color: var(--elyra-danger); }
</style>
