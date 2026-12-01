/** Person (RFC 0096): a person on a record, and the history naming them. */
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/svelte";
import { tick } from "svelte";
import Person from "./Person.svelte";
import History from "./History.svelte";
import Activity from "./Activity.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const now = Math.floor(Date.now() / 1000);
const line = { id: 1, model: "cases", record: "4", title: "2041", at: now - 60, user: { id: "7", name: "Ada" }, action: "updated", changes: { handler_id: ["7", "9"] }, names: { 7: "Ada", 9: "Grace" }, batch: null, batch_size: null };

describe("Person", () => {
  it("is a name with its avatar, or nobody", () => {
    const { container } = render(Person, { person: { id: "9", name: "Grace Hopper" } });
    expect(screen.getByText("Grace Hopper")).toBeTruthy();
    expect(container.querySelector(".elyra-avatar")).toBeTruthy();
    render(Person, { person: null });
    expect(screen.getByText("Nobody")).toBeTruthy();
  });

  it("the history and the activity say a person field by name", async () => {
    render(History, { of: async () => [line], fields: { handler_id: "Handler" } });
    await settle();
    expect(document.querySelector(".elyra-history").textContent).toContain("Handler from Ada to Grace");
    render(Activity, { of: async () => [line], models: { cases: { label: "Cases", one: "case", fields: { handler_id: "Handler" } } } });
    await settle();
    expect(document.querySelector(".elyra-activity").textContent).toContain("Handler from Ada to Grace");
  });
});
