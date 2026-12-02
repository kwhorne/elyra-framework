/** Time in stage (RFC 0110): since when on the badge and the card, and the times per stage. */
import { describe, expect, it } from "vitest";
import { render } from "@testing-library/svelte";
import { tick } from "svelte";
import Board from "./Board.svelte";
import StageBadge from "./StageBadge.svelte";
import StageTimes from "./StageTimes.svelte";
import { span } from "./internal/durations.js";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const DAY = 86_400;
const now = 1_764_633_600;

describe("durations", () => {
  it("say the largest unit that reads well", () => {
    const words = {
      minutes: (n) => `${n}m`,
      hours: (n) => `${n}h`,
      days: (n) => `${n}d`,
      weeks: (n) => `${n}w`,
      months: (n) => `${n}mo`,
    };
    expect(span(10, words)).toBe("1m");
    expect(span(45 * 60, words)).toBe("45m");
    expect(span(5 * 3600, words)).toBe("5h");
    expect(span(5 * DAY, words)).toBe("5d");
    expect(span(20 * DAY, words)).toBe("2w");
    expect(span(95 * DAY, words)).toBe("3mo");
  });
});

describe("StageBadge: since (RFC 0110)", () => {
  it("adds how long, and marks it stale", () => {
    const { container } = render(StageBadge, { stage: { key: "waiting", label: "Waiting", closed: false }, since: now - 5 * DAY, now });
    const badge = container.querySelector(".elyra-stage-badge");
    expect(badge.textContent).toBe("Waiting · 5 days");
    expect(badge.classList.contains("warning")).toBe(false);
    container.remove();
    const { container: late } = render(StageBadge, { stage: { key: "waiting", label: "Waiting", closed: false }, since: now - 5 * DAY, now, stale: true });
    const stale = late.querySelector(".elyra-stage-badge");
    expect(stale.classList.contains("warning")).toBe(true);
    expect(stale.getAttribute("title")).toBe("Stale");
  });

  it("without since, as before", () => {
    const { container } = render(StageBadge, { stage: "open" });
    expect(container.querySelector(".elyra-stage-badge").textContent).toBe("Open");
  });
});

describe("Board: time in stage (RFC 0110)", () => {
  it("a card says how long it's been there, a stale one marked", async () => {
    const board = {
      now,
      stages: [
        {
          key: "waiting",
          label: "Waiting",
          closed: false,
          count: 2,
          data: [
            { id: 1, name: "Acme", stage_next: [], stage_since: now - 3600 * 2, stale: false },
            { id: 2, name: "Globex", stage_next: [], stage_since: now - 6 * DAY, stale: true },
            { id: 3, name: "Initech", stage_next: [] },
          ],
        },
      ],
    };
    const { container } = render(Board, { board, onmove: async () => ({}) });
    await settle();
    const [acme, globex, initech] = container.querySelectorAll(".card");
    expect(acme.querySelector(".since").textContent).toContain("2 hours in this stage");
    expect(acme.classList.contains("stale")).toBe(false);
    expect(globex.querySelector(".since").textContent).toContain("6 days in this stage");
    expect(globex.querySelector(".since .stale").textContent).toBe("Stale");
    expect(globex.classList.contains("stale")).toBe(true);
    // Not known: nothing said.
    expect(initech.querySelector(".since")).toBeNull();
  });
});

describe("StageTimes", () => {
  const times = () => ({
    stages: [
      { key: "new", label: "New", closed: false, entered: 41, left: 38, median: 3600 * 5, p90: DAY * 2, now: 3, oldest: now - DAY },
      { key: "waiting", label: "Waiting", closed: false, entered: 12, left: 9, median: DAY * 2, p90: DAY * 11, now: 9, oldest: now - 70 * DAY },
      { key: "solved", label: "Solved", closed: true, entered: 30, left: 0, median: null, p90: null, now: 120, oldest: null },
    ],
    cycle: { count: 30, median: DAY * 4, p90: DAY * 14 },
    from: now - 30 * DAY,
    to: now,
  });

  it("a row per stage on one scale, its counts, and the cycle", async () => {
    const { container } = render(StageTimes, { times: times(), now });
    await settle();
    const rows = [...container.querySelectorAll("tbody tr")];
    expect(rows.map((r) => r.querySelector("th").textContent)).toEqual(["New", "Waiting", "Solved"]);
    const waiting = rows[1];
    expect(waiting.textContent).toContain("2 days · 11 days");
    expect(waiting.textContent).toContain("12 entered, 9 left");
    expect(waiting.textContent).toContain("9 now, the oldest 2 months");
    // The longest 90th percentile is the scale: its median a share of it.
    expect(waiting.querySelector(".median").style.width).toBe("18.2%");
    expect(waiting.querySelector(".p90").style.left).toBe("100.0%");
    expect(waiting.querySelector(".bar").getAttribute("aria-label")).toBe("Median 2 days, 90th percentile 11 days");
    // A closed stage with no stays left: no bar.
    expect(rows[2].querySelector(".bar")).toBeNull();
    expect(rows[2].textContent).toContain("120 now");
    expect(container.querySelector(".cycle").textContent.replace(/\s+/g, " ")).toContain("From the first stage to closed: 30 closed · Median 4 days · 90th percentile 2 weeks");
  });

  it("says so when nothing moved", async () => {
    const empty = { stages: [{ key: "new", label: "New", closed: false, entered: 0, left: 0, median: null, p90: null, now: 0, oldest: null }], cycle: { count: 0, median: null, p90: null } };
    const { container } = render(StageTimes, { times: empty });
    await settle();
    expect(container.textContent).toContain("Nothing moved in this period");
  });
});
