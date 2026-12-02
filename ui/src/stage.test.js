/** Stage and StageBadge (RFC 0107): a record's stage, and the ways it moves on. */
import { describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import Stage from "./Stage.svelte";
import StageBadge from "./StageBadge.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const stages = [
  { key: "new", label: "New", closed: false },
  { key: "open", label: "In progress", closed: false },
  { key: "solved", label: "Solved", closed: true },
];

describe("StageBadge", () => {
  it("names a key by the model's stages, coloured by where it is", () => {
    const badge = (props) => {
      const { container } = render(StageBadge, props);
      const el = container.querySelector(".elyra-stage-badge");
      container.remove();
      return el;
    };
    const first = badge({ stage: "new", stages });
    expect(first.textContent).toBe("New");
    expect(first.classList.contains("neutral")).toBe(true);
    const open = badge({ stage: "open", stages });
    expect(open.textContent).toBe("In progress");
    expect(open.classList.contains("accent")).toBe(true);
    expect(badge({ stage: "solved", stages }).classList.contains("success")).toBe(true);
    // A key it doesn't know, humanized; an object as the server answers it.
    expect(badge({ stage: "waiting_for_customer" }).textContent).toBe("Waiting for customer");
    expect(badge({ stage: { key: "x", label: "Ex", closed: true } }).textContent).toBe("Ex");
    expect(badge({ stage: null })).toBeNull();
  });
});

describe("Stage", () => {
  it("offers the one way on as a button, and moves", async () => {
    const moved = [];
    let answer = { stage: "new", label: "New", closed: false, next: [{ key: "open", label: "In progress", closed: false }] };
    const done = [];
    const { container, getByRole } = render(Stage, {
      of: async () => answer,
      onmove: async (to) => {
        moved.push(to);
        return { stage: "open", label: "In progress", closed: false, next: [{ key: "solved", label: "Solved", closed: true }] };
      },
      ondone: (state) => done.push(state.stage),
    });
    await settle();
    expect(container.querySelector(".elyra-stage-badge").textContent).toBe("New");
    await fireEvent.click(getByRole("button", { name: "Mark as In progress" }));
    await settle();
    expect(moved).toEqual(["open"]);
    expect(done).toEqual(["open"]);
    expect(container.querySelector(".elyra-stage-badge").textContent).toBe("In progress");
    expect(getByRole("button", { name: "Mark as Solved" })).toBeTruthy();
  });

  it("offers more as a menu", async () => {
    const state = {
      stage: "open",
      label: "In progress",
      closed: false,
      next: [
        { key: "waiting", label: "Waiting", closed: false },
        { key: "solved", label: "Solved", closed: true },
      ],
    };
    const moved = [];
    const { getByRole, findByRole } = render(Stage, { current: state, onmove: async (to) => moved.push(to) });
    await settle();
    await fireEvent.click(getByRole("button", { name: /Move to/ }));
    await fireEvent.click(await findByRole("menuitem", { name: "Solved" }));
    await settle();
    expect(moved).toEqual(["solved"]);
  });

  it("says the server's refusal, and nothing to do is no button", async () => {
    const state = { stage: "open", label: "In progress", closed: false, next: [{ key: "signed", label: "Signed", closed: false }] };
    const { getByRole, container } = render(Stage, {
      current: state,
      onmove: async () => {
        throw new Error("Not approved yet: Signed needs an approval.");
      },
    });
    await fireEvent.click(getByRole("button", { name: "Mark as Signed" }));
    await settle();
    expect(getByRole("alert").textContent).toContain("Not approved yet");
    container.remove();

    const { container: none } = render(Stage, { current: { ...state, next: [] }, onmove: async () => {} });
    expect(none.querySelector("button")).toBeNull();
    expect(none.querySelector(".elyra-stage-badge").textContent).toBe("In progress");
  });
});
