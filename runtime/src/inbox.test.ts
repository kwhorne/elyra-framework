/**
 * The inbox's count (RFC 0099): read once when subscribed, again on the
 * notices that change it and on `refresh()`, summed over the sections.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { encode } from "@msgpack/msgpack";
import { drainPump, stubPendingFetch, tick, type PendingCall } from "./test-support.js";

(globalThis as Record<string, unknown>).__ELYRA__ = { token: "test-token" };

const { inboxCount } = await import("./index.js");

const last = (xs: number[]) => xs[xs.length - 1];

let pending: PendingCall[] = [];
let unsubscribes: Array<() => void> = [];

afterEach(async () => {
  await drainPump(pending, unsubscribes);
  vi.unstubAllGlobals();
});

async function nextPoll(): Promise<PendingCall> {
  for (;;) {
    await tick();
    const at = pending.findIndex((p) => p.url.endsWith("/__events"));
    if (at >= 0) return pending.splice(at, 1)[0]!;
  }
}

const notice = (data: Record<string, unknown>) => [
  "elyra:notification",
  {
    notification: { id: String(Math.random()), kind: "x", data, readAt: null, createdAt: null },
    presented: { title: "t", body: null, url: null },
    shown: "toast",
  },
];

describe("inboxCount", () => {
  it("is the sections' sum, read once, again on the notices that change it, and on refresh", async () => {
    pending = stubPendingFetch();
    let answer = { waiting: 1, assigned: 2, reminders: 0 };
    const read = vi.fn(async () => answer);
    const count = inboxCount(read);
    const seen: number[] = [];
    unsubscribes.push(count.subscribe((n) => seen.push(n)));
    // A second subscriber shares the read.
    unsubscribes.push(count.subscribe(() => {}));
    await vi.waitFor(() => expect(last(seen)).toBe(3));
    expect(read).toHaveBeenCalledTimes(1);

    // Asked to approve: read again. A notice of another kind: not.
    answer = { waiting: 2, assigned: 2, reminders: 0 };
    (await nextPoll()).resolve(new Response(encode([notice({ action: "approval" }), notice({ action: "comment" })]), { status: 200 }));
    await vi.waitFor(() => expect(last(seen)).toBe(4));
    expect(read).toHaveBeenCalledTimes(2);

    // A reminder due, and assigned.
    answer = { waiting: 2, assigned: 3, reminders: 1 };
    (await nextPoll()).resolve(new Response(encode([notice({ reminder: 7 })]), { status: 200 }));
    await vi.waitFor(() => expect(last(seen)).toBe(6));

    // Work escalated to the user (RFC 0109).
    answer = { waiting: 2, assigned: 3, reminders: 1, escalated: 1 } as typeof answer;
    (await nextPoll()).resolve(new Response(encode([notice({ action: "escalated" })]), { status: 200 }));
    await vi.waitFor(() => expect(last(seen)).toBe(7));

    // The page acted: refresh. A failed read keeps the last count.
    answer = { waiting: 1, assigned: 3, reminders: 1 };
    await count.refresh();
    expect(last(seen)).toBe(5);
    read.mockRejectedValueOnce(new Error("offline"));
    await count.refresh();
    expect(last(seen)).toBe(5);
  });
});
