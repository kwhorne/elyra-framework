/** Team and TakeIt (RFC 0102): a team on a record, taken by one of it; the inbox's For my teams. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Team from "./Team.svelte";
import TakeIt from "./TakeIt.svelte";
import Inbox from "./Inbox.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const now = Math.floor(Date.now() / 1000);

describe("Team", () => {
  it("is a name with its initial, or no team", () => {
    const { container } = render(Team, { team: { id: "1", name: "Support" } });
    expect(screen.getByText("Support")).toBeTruthy();
    expect(container.querySelector(".elyra-avatar")).toBeTruthy();
    render(Team, { team: null });
    expect(screen.getByText("No team")).toBeTruthy();
  });
});

describe("TakeIt", () => {
  it("takes it, and says when someone was first", async () => {
    const user = userEvent.setup();
    const ondone = vi.fn();
    const ontake = vi.fn(async () => ({ handler_id: "9" }));
    render(TakeIt, { ontake, ondone });
    await user.click(screen.getByRole("button", { name: "Take it" }));
    await settle();
    expect(ondone).toHaveBeenCalledWith({ handler_id: "9" });
    document.body.innerHTML = "";
    render(TakeIt, { ontake: async () => Promise.reject(new Error("Someone took it already.")) });
    await user.click(screen.getByRole("button", { name: "Take it" }));
    await settle();
    expect(screen.getByRole("alert").textContent).toBe("Someone took it already.");
  });

  it("isn't there when it can't be taken", () => {
    render(TakeIt, { can: false, ontake: vi.fn() });
    expect(screen.queryByRole("button")).toBeNull();
  });
});

describe("Inbox: For my teams", () => {
  const item = { model: "cases", record: "88", kind: "case", title: "Broken delivery", url: "/cases/88", since: now - 60, team: { id: "1", name: "Support" } };
  const inbox = () => ({ waiting: [], assigned: [], team: [item], reminders: [], counts: { waiting: 0, assigned: 0, team: 1, reminders: 0 } });

  it("lists what's given to the user's teams, each taken from there", async () => {
    const user = userEvent.setup();
    const of = vi.fn(async () => inbox());
    const ontake = vi.fn(async () => {});
    const onchange = vi.fn();
    render(Inbox, { of, ontake, onchange });
    await settle();
    const root = document.querySelector(".elyra-inbox");
    expect(root.textContent).toContain("For my teams");
    expect(root.textContent).toContain("Support");
    await user.click(screen.getByRole("button", { name: "Take it" }));
    await settle();
    expect(ontake).toHaveBeenCalledWith(item);
    expect(of).toHaveBeenCalledTimes(2);
    expect(onchange).toHaveBeenCalled();
  });

  it("has no such section when the server has no teams", async () => {
    render(Inbox, { of: async () => ({ waiting: [], assigned: [{ ...item, team: undefined }], reminders: [], counts: { waiting: 0, assigned: 1, reminders: 0 } }) });
    await settle();
    expect(document.querySelector(".elyra-inbox").textContent).not.toContain("For my teams");
  });
});
