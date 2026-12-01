<!--
  A record's approval (RFC 0097): its state (*Not sent for approval*,
  *Waiting for Grace*, *Approved by Grace*, *Declined by Grace* and why),
  and the buttons the server says the user may press. `of()` reads `{
  approval, can }`, as `{p}_approval(id)` answers; `onask(person, note)`,
  `onapprove()`, `ondecline(reason)` and `onwithdraw()` write, and answer
  the same. `people(search)` gives the picker its people.
-->
<script>
  import { useAppLocale, useWords } from "./internal/words.js";
  import Button from "./Button.svelte";
  import Combobox from "./Combobox.svelte";

  let {
    of,
    onask = undefined,
    onapprove = undefined,
    ondecline = undefined,
    onwithdraw = undefined,
    people = undefined,
    watch = undefined,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("approval", () => labels);
  const appLocale = useAppLocale();

  let state = $state(null);
  let failed = $state(null);
  let busy = $state(false);
  /** The open form: `ask` or `decline`. */
  let form = $state(null);
  let person = $state(null);
  let personName = $state("");
  let note = $state("");
  let reason = $state("");

  async function read() {
    try {
      state = (await of()) ?? null;
      failed = null;
    } catch (error) {
      failed = error?.message ?? String(error);
    }
  }
  let source = null;
  let seen;
  $effect(() => {
    const now = watch;
    if (of === source && now === seen) return;
    source = of;
    seen = now;
    void read();
  });

  async function act(write) {
    if (busy) return;
    busy = true;
    failed = null;
    try {
      const answer = await write();
      if (answer && "can" in answer) state = answer;
      else await read();
      form = null;
      person = null;
      personName = "";
      note = "";
      reason = "";
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      busy = false;
    }
  }

  const approval = $derived(state?.approval?.state === "withdrawn" ? null : (state?.approval ?? null));
  const can = $derived(state?.can ?? {});
  const when = (s) => new Date(s * 1000).toLocaleString(appLocale(), { dateStyle: "medium", timeStyle: "short" });
</script>

<section class="elyra-approval {className}" aria-label={words.approval} {...rest}>
  <p class="state" class:approved={approval?.state === "approved"} class:declined={approval?.state === "declined"}>
    {#if !approval}{words.notAsked}
    {:else if approval.state === "waiting"}{words.waitingFor(approval.asked_of.name)}
    {:else if approval.state === "approved"}{words.approvedBy(approval.asked_of.name)}
    {:else if approval.state === "declined"}{words.declinedBy(approval.asked_of.name)}{/if}
    {#if approval}<time datetime={new Date((approval.decided_at ?? approval.at) * 1000).toISOString()}>{when(approval.decided_at ?? approval.at)}</time>{/if}
  </p>
  {#if approval}
    <p class="by">{words.askedBy(approval.asked_by.name)}{#if approval.note}: <span class="note">{approval.note}</span>{/if}</p>
    {#if approval.state === "declined" && approval.reason}<p class="reason">{approval.reason}</p>{/if}
  {/if}
  {#if failed}<p class="failed" role="alert">{failed}</p>{/if}

  {#if form === "ask"}
    <div class="form">
      <label><span>{words.person}</span>
        <Combobox bind:value={person} bind:label={personName} options={people} optionValue="id" optionLabel="name" aria-label={words.person} />
      </label>
      <textarea bind:value={note} aria-label={words.note} placeholder={words.note} rows="2"></textarea>
      <div class="actions">
        <Button size="sm" variant="ghost" onclick={() => (form = null)}>{words.cancel}</Button>
        <Button size="sm" disabled={!person || busy} onclick={() => act(() => onask(String(person), note.trim()))}>{words.send}</Button>
      </div>
    </div>
  {:else if form === "decline"}
    <div class="form">
      <textarea bind:value={reason} aria-label={words.reason} placeholder={words.reason} rows="2"></textarea>
      <div class="actions">
        <Button size="sm" variant="ghost" onclick={() => (form = null)}>{words.cancel}</Button>
        <Button size="sm" variant="danger" disabled={!reason.trim() || busy} onclick={() => act(() => ondecline(reason.trim()))}>{words.declineAction}</Button>
      </div>
    </div>
  {:else}
    <div class="actions">
      {#if can.approve && onapprove}<Button size="sm" variant="primary" disabled={busy} onclick={() => act(() => onapprove())}>{words.approve}</Button>{/if}
      {#if can.decline && ondecline}<Button size="sm" variant="ghost" onclick={() => (form = "decline")}>{words.decline}</Button>{/if}
      {#if can.withdraw && onwithdraw}<Button size="sm" variant="ghost" disabled={busy} onclick={() => act(() => onwithdraw())}>{words.withdraw}</Button>{/if}
      {#if can.ask && onask && approval?.state !== "waiting"}<Button size="sm" variant="ghost" onclick={() => (form = "ask")}>{words.ask}</Button>{/if}
    </div>
  {/if}
</section>

<style>
  .elyra-approval { display: grid; gap: 6px; }
  .elyra-approval p { margin: 0; }
  .elyra-approval .state { display: flex; flex-wrap: wrap; gap: 8px; align-items: baseline; font-weight: 500; }
  .elyra-approval .state.approved { color: var(--elyra-success, var(--elyra-accent)); }
  .elyra-approval .state.declined { color: var(--elyra-danger); }
  .elyra-approval time, .elyra-approval .by { color: var(--elyra-muted); font-size: 0.9em; font-weight: normal; }
  .elyra-approval .reason, .elyra-approval .note { overflow-wrap: anywhere; }
  .elyra-approval .form { display: grid; gap: 6px; }
  .elyra-approval .form label { display: grid; gap: 4px; color: var(--elyra-muted); font-size: 0.9em; }
  .elyra-approval textarea { font: inherit; padding: 4px 8px; border: 1px solid var(--elyra-border); border-radius: 6px; background: var(--elyra-bg); color: var(--elyra-text); resize: vertical; }
  .elyra-approval .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .elyra-approval .failed { color: var(--elyra-danger); }
</style>
