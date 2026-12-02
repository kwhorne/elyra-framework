/** DueBadge (RFC 0106): when a record's work is due; the inbox's badge. */
import { describe, expect, it } from "vitest";
import { render } from "@testing-library/svelte";
import { tick } from "svelte";
import DueBadge from "./DueBadge.svelte";
import Inbox from "./Inbox.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
/** Wednesday 2 December 2026, noon here, in Unix seconds. */
const noon = Math.floor(new Date(2026, 11, 2, 12).getTime() / 1000);
const badge = (due, now = noon) => {
  const { container } = render(DueBadge, { due, now });
  const el = container.querySelector(".elyra-due");
  container.remove();
  return el;
};

describe("DueBadge", () => {
  it("says a day's due date", () => {
    expect(badge("2026-12-02").textContent).toBe("Due today");
    expect(badge("2026-12-03").textContent).toBe("Due tomorrow");
    expect(badge("2026-12-05").textContent).toBe("Due Sat, Dec 5");
    expect(badge("2026-12-20").textContent).toBe("Due Dec 20");
    expect(badge("2027-01-20").textContent).toBe("Due Jan 20, 2027");
    for (const day of ["2026-12-02", "2026-12-03"]) expect(badge(day).classList.contains("overdue")).toBe(false);
  });

  it("says how late, in the danger colour", () => {
    const one = badge("2026-12-01");
    expect(one.textContent).toBe("1 day overdue");
    expect(one.classList.contains("overdue")).toBe(true);
    expect(badge("2026-11-28").textContent).toBe("4 days overdue");
  });

  it("takes a moment: earlier today is overdue, later is today", () => {
    const at = (h) => Math.floor(new Date(2026, 11, 2, h).getTime() / 1000);
    expect(badge(at(9)).textContent).toBe("Overdue");
    expect(badge(at(15)).textContent).toBe("Due today");
    // The inbox's day: the midnight after it.
    expect(badge(Math.floor(new Date(2026, 11, 3).getTime() / 1000)).textContent).toBe("Due today");
    expect(badge(new Date(2026, 11, 2, 15).toISOString()).textContent).toBe("Due today");
  });

  it("is nothing without a date", () => {
    expect(badge(null)).toBeNull();
    expect(badge("")).toBeNull();
    expect(badge("soon")).toBeNull();
  });
});

describe("Inbox: due", () => {
  it("shows each item's badge by the server's clock", async () => {
    const item = (record, due) => ({ model: "cases", record, kind: "case", title: `Case ${record}`, url: `/cases/${record}`, since: noon - 60, due, overdue: due <= noon });
    const midnight = (d) => Math.floor(new Date(2026, 11, d).getTime() / 1000);
    render(Inbox, {
      of: async () => ({
        waiting: [],
        assigned: [item("1", midnight(2)), item("2", midnight(4)), { ...item("3"), due: undefined }],
        reminders: [],
        counts: { waiting: 0, assigned: 3, reminders: 0 },
        overdue: 1,
        now: noon,
      }),
    });
    await settle();
    const badges = [...document.querySelectorAll(".elyra-inbox .elyra-due")].map((b) => b.textContent);
    expect(badges).toEqual(["1 day overdue", "Due tomorrow"]);
  });
});
