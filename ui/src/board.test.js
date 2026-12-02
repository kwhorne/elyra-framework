/** Board (RFC 0108): a list by its stages, a card moved from one to the next. */
import { describe, expect, it } from "vitest";
import { fireEvent, render, within } from "@testing-library/svelte";
import { tick } from "svelte";
import Board from "./Board.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const card = (id, name, next = []) => ({ id, name, stage_next: next });
const board = () => ({
  stages: [
    { key: "new", label: "New", closed: false, count: 1, data: [card(1, "Acme", ["open"])] },
    { key: "open", label: "In progress", closed: false, count: 3, data: [card(2, "Globex", ["waiting", "solved"]), card(3, "Initech", ["solved"])] },
    { key: "waiting", label: "Waiting", closed: false, count: 0, data: [] },
    { key: "solved", label: "Solved", closed: true, count: 7, data: [card(9, "Umbrella", ["open"])] },
  ],
});
const column = (container, key) => container.querySelector(`.column[data-stage="${key}"]`);
const cards = (container, key) => [...column(container, key).querySelectorAll(".card")].map((c) => c.getAttribute("aria-label"));

describe("Board", () => {
  it("shows a column per stage, its count, and a closed one folded", async () => {
    const { container, getByRole } = render(Board, { board: board(), onmove: async () => ({}) });
    await settle();
    expect([...container.querySelectorAll(".column h3")].map((h) => h.textContent)).toEqual(["New", "In progress", "Waiting", "Solved"]);
    expect(column(container, "open").querySelector(".count").textContent).toBe("3");
    expect(cards(container, "open")).toEqual(["Globex", "Initech"]);
    // Solved is folded to its count; opened, its latest.
    expect(cards(container, "solved")).toEqual([]);
    await fireEvent.click(getByRole("button", { name: "Show 7" }));
    expect(cards(container, "solved")).toEqual(["Umbrella"]);
  });

  it("moves a card from its menu, at once", async () => {
    const moved = [];
    const { container } = render(Board, {
      board: board(),
      onmove: async (record, to) => {
        moved.push([record.id, to]);
        return { stage: to, next: [{ key: "open" }] };
      },
    });
    await settle();
    const globex = column(container, "open").querySelector('.card[aria-label="Globex"]');
    await fireEvent.click(within(globex).getByRole("button", { name: /Move to/ }));
    await fireEvent.click(within(document.body).getByRole("menuitem", { name: "Waiting" }));
    await settle();
    expect(moved).toEqual([[2, "waiting"]]);
    expect(cards(container, "waiting")).toEqual(["Globex"]);
    expect(cards(container, "open")).toEqual(["Initech"]);
    expect(column(container, "waiting").querySelector(".count").textContent).toBe("1");
    expect(column(container, "open").querySelector(".count").textContent).toBe("2");
  });

  it("puts a refused card back, and says why", async () => {
    const { container, getByRole } = render(Board, {
      board: board(),
      onmove: async () => {
        throw new Error("Not approved yet");
      },
    });
    await settle();
    const acme = column(container, "new").querySelector(".card");
    await fireEvent.click(within(acme).getByRole("button", { name: /Move to/ }));
    await fireEvent.click(within(document.body).getByRole("menuitem", { name: "In progress" }));
    await settle();
    expect(cards(container, "new")).toEqual(["Acme"]);
    expect(cards(container, "open")).toEqual(["Globex", "Initech"]);
    expect(getByRole("alert").textContent).toContain("Not approved yet");
  });

  it("moves by dragging, only where it may go", async () => {
    const moved = [];
    const { container } = render(Board, { board: board(), onmove: async (r, to) => moved.push([r.id, to]) });
    await settle();
    const initech = column(container, "open").querySelector('.card[aria-label="Initech"]');
    const dataTransfer = { setData() {}, effectAllowed: "" };
    await fireEvent.dragStart(initech, { dataTransfer });
    // Waiting isn't where Initech may go: dimmed, and dropping there does nothing.
    expect(column(container, "waiting").classList.contains("dim")).toBe(true);
    expect(column(container, "solved").classList.contains("goes")).toBe(true);
    await fireEvent.drop(column(container, "waiting"), { dataTransfer });
    await settle();
    expect(moved).toEqual([]);
    await fireEvent.dragStart(initech, { dataTransfer });
    await fireEvent.dragOver(column(container, "solved"), { dataTransfer });
    await fireEvent.drop(column(container, "solved"), { dataTransfer });
    await settle();
    expect(moved).toEqual([[3, "solved"]]);
  });

  it("moves by the keyboard: Space, an arrow, Space", async () => {
    const moved = [];
    const { container } = render(Board, { board: board(), onmove: async (r, to) => moved.push([r.id, to]) });
    await settle();
    const globex = column(container, "open").querySelector('.card[aria-label="Globex"]');
    await fireEvent.keyDown(globex, { key: " " });
    expect(container.querySelector(".said").textContent).toContain("Picked up Globex");
    expect(column(container, "waiting").classList.contains("goes")).toBe(true);
    await fireEvent.keyDown(globex, { key: "ArrowRight" });
    expect(column(container, "solved").classList.contains("goes")).toBe(true);
    await fireEvent.keyDown(globex, { key: " " });
    await settle();
    expect(moved).toEqual([[2, "solved"]]);
    expect(container.querySelector(".said").textContent).toBe("Globex moved to Solved");
    // Esc puts it back without a move.
    const initech = column(container, "open").querySelector('.card[aria-label="Initech"]');
    await fireEvent.keyDown(initech, { key: " " });
    await fireEvent.keyDown(initech, { key: "Escape" });
    expect(moved.length).toBe(1);
  });

  it("asks for a column's next page", async () => {
    const asked = [];
    const { container, getByRole } = render(Board, {
      board: board(),
      onmove: async () => ({}),
      onmore: async (key, page) => {
        asked.push([key, page]);
        return [card(4, "Hooli"), card(2, "Globex")];
      },
    });
    await settle();
    await fireEvent.click(within(column(container, "open")).getByRole("button", { name: "1 more" }));
    await settle();
    expect(asked).toEqual([["open", 2]]);
    expect(cards(container, "open")).toEqual(["Globex", "Initech", "Hooli"]);
    expect(within(column(container, "open")).queryByRole("button", { name: /more/ })).toBeNull();
  });
});
