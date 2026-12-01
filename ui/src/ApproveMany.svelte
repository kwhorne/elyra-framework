<!--
  Approve or decline many records at once (RFC 0100), for a `<Table>`'s
  `bulk(selected, clear)` snippet: *Approve 12* (asking first when it's
  more than one) and *Decline 12…* (with one reason for all). `ids` are
  the selected keys, sent in calls of 500; `onapprove(ids)` and
  `ondecline(ids, reason)` answer `{ decided, skipped: [{ id, why }] }`, as
  `{p}_approve_many` and `{p}_decline_many` do. After, a toast says how
  many were decided and why the rest were skipped, `ondone(result)` is
  called, and `clear()` empties the selection.
-->
<script>
  import { toast } from "@elyra/runtime";
  import { useWords } from "./internal/words.js";
  import Button from "./Button.svelte";

  let {
    ids = [],
    onapprove = undefined,
    ondecline = undefined,
    clear = undefined,
    ondone = undefined,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("approval", () => labels);
  /** The most keys one call takes, as the server allows. */
  const CHUNK = 500;
  const WHY = { "not-waiting": "skippedNotWaiting", "not-asked": "skippedNotAsked", own: "skippedOwn", missing: "skippedMissing", hidden: "skippedHidden" };

  let busy = $state(false);
  let declining = $state(false);
  let reason = $state("");

  async function run(write) {
    if (busy || ids.length === 0) return;
    busy = true;
    const result = { decided: [], skipped: [] };
    try {
      for (let at = 0; at < ids.length; at += CHUNK) {
        const answer = (await write(ids.slice(at, at + CHUNK))) ?? {};
        result.decided.push(...(answer.decided ?? []));
        result.skipped.push(...(answer.skipped ?? []));
      }
      say(result);
      declining = false;
      reason = "";
      ondone?.(result);
      clear?.();
    } catch (error) {
      // What was decided before the failing call stays decided.
      if (result.decided.length) say(result);
      toast(error?.message ?? String(error), { variant: "danger" });
    } finally {
      busy = false;
    }
  }

  function say({ decided, skipped }) {
    let text = words.decided(decided.length);
    if (skipped.length) {
      const whys = [...new Set(skipped.map((s) => s.why))].map((w) => words[WHY[w]] ?? w);
      text += ` · ${words.skipped(skipped.length)}: ${whys.join(", ")}`;
    }
    toast(text, { variant: skipped.length ? "warning" : "success" });
  }
</script>

<span class="elyra-approve-many {className}" {...rest}>
  {#if declining}
    <input class="reason" bind:value={reason} aria-label={words.reason} placeholder={words.reason} />
    <Button size="sm" variant="ghost" onclick={() => ((declining = false), (reason = ""))}>{words.cancel}</Button>
    <Button size="sm" variant="danger" disabled={!reason.trim() || busy} onclick={() => run((chunk) => ondecline(chunk, reason.trim()))}>{words.declineAction}</Button>
  {:else}
    {#if onapprove}
      <Button
        size="sm"
        variant="primary"
        disabled={busy || ids.length === 0}
        confirm={ids.length > 1 ? words.confirmApprove(ids.length) : undefined}
        confirmLabel={words.approve}
        onclick={() => run((chunk) => onapprove(chunk))}>{words.approveMany(ids.length)}</Button
      >
    {/if}
    {#if ondecline}<Button size="sm" variant="ghost" disabled={busy || ids.length === 0} onclick={() => (declining = true)}>{words.declineMany(ids.length)}</Button>{/if}
  {/if}
</span>

<style>
  .elyra-approve-many { display: inline-flex; gap: 6px; align-items: center; }
  .elyra-approve-many .reason {
    font: inherit; padding: 4px 8px; border-radius: 6px; min-width: 200px;
    border: 1px solid var(--elyra-border); background: var(--elyra-surface); color: var(--elyra-text);
  }
</style>
