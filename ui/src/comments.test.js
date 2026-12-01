/** Comments (RFC 0092): a record's conversation, its mentions, live. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Comments from "./Comments.svelte";
import { mentionsOf, segments, toStored, toTyped } from "./internal/comments.js";
import { confirm, emit, listeners_of } from "./test/runtime.js";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const now = Math.floor(Date.now() / 1000);
const ada = { id: "7", name: "Ada" };
const grace = { id: "9", name: "Grace Hopper" };
const comment = (id, more) => ({ id, model: "invoices", record: "1", at: now - 60, author: ada, body: `note ${id}`, mentions: [], edited_at: null, ...more });
const shown = () => [...document.querySelectorAll(".elyra-comments ol > li .body")].map((p) => p.textContent);

describe("a comment's text", () => {
  it("stores a mention by id and shows it by name", () => {
    const stored = toStored("@Grace Hopper and @Ada, see @Grace Hopper", [ada, grace]);
    expect(stored).toBe("@[Grace Hopper](9) and @[Ada](7), see @[Grace Hopper](9)");
    expect(toTyped(stored)).toBe("@Grace Hopper and @Ada, see @Grace Hopper");
    expect(mentionsOf(stored)).toEqual([grace, ada]);
    // Not picked: stays text.
    expect(toStored("@Nobody here", [ada])).toBe("@Nobody here");
  });

  it("is plain text: a mention and a link are its only parts", () => {
    expect(segments("Hi @[Ada](7), see https://example.com/a?b=1. <b>no</b>")).toEqual([
      { kind: "text", text: "Hi " },
      { kind: "mention", name: "Ada", id: "7" },
      { kind: "text", text: ", see " },
      { kind: "link", href: "https://example.com/a?b=1", text: "https://example.com/a?b=1" },
      { kind: "text", text: ". <b>no</b>" },
    ]);
  });
});

describe("Comments", () => {
  it("reads oldest first, earlier ones above, a mention by name", async () => {
    const of = vi.fn(async (before) => (before === null ? [comment(5, { body: "@[Grace Hopper](9) ok?" }), comment(4)] : [comment(3)]));
    render(Comments, { of, pageSize: 2 });
    await settle();
    expect(shown()).toEqual(["note 4", "@Grace Hopper ok?"]);
    expect(document.querySelector(".mention").textContent).toBe("@Grace Hopper");
    await userEvent.click(screen.getByRole("button", { name: "Earlier comments" }));
    await settle();
    expect(of).toHaveBeenLastCalledWith(4);
    expect(shown()).toEqual(["note 3", "note 4", "@Grace Hopper ok?"]);
  });

  it("posts with ⌘Enter, a picked mention stored by id", async () => {
    const onpost = vi.fn(async (body) => comment(6, { body }));
    const people = vi.fn(async (q) => [grace, ada].filter((p) => p.name.toLowerCase().startsWith(q.toLowerCase())));
    render(Comments, { of: async () => [], onpost, people });
    await settle();
    const box = screen.getByRole("textbox", { name: "Write a comment…" });
    await userEvent.type(box, "Ask @gr");
    await settle();
    expect(people).toHaveBeenLastCalledWith("gr");
    const options = screen.getAllByRole("option");
    expect(options).toHaveLength(1);
    expect(options[0].textContent).toContain("Grace Hopper");
    await userEvent.keyboard("{Enter}");
    await settle();
    expect(box.value).toBe("Ask @Grace Hopper ");
    await userEvent.type(box, "please");
    await userEvent.keyboard("{Meta>}{Enter}{/Meta}");
    await settle();
    expect(onpost).toHaveBeenCalledWith("Ask @[Grace Hopper](9) please");
    expect(box.value).toBe("");
    expect(shown()).toEqual(["Ask @Grace Hopper please"]);
  });

  it("Backspace takes a mention whole", async () => {
    render(Comments, { of: async () => [], onpost: vi.fn(), people: async () => [ada] });
    await settle();
    const box = screen.getByRole("textbox", { name: "Write a comment…" });
    await userEvent.type(box, "@a");
    await settle();
    await userEvent.keyboard("{Enter}");
    await settle();
    await userEvent.keyboard("{Backspace}{Backspace}");
    await settle();
    expect(box.value).toBe("");
  });

  it("edits and deletes one's own, asked first; not another's", async () => {
    const onedit = vi.fn(async (c, body) => ({ ...c, body, edited_at: now }));
    const ondelete = vi.fn(async () => {});
    render(Comments, { of: async () => [comment(2, { author: grace }), comment(1)], me: "7", onedit, ondelete });
    await settle();
    expect(screen.getAllByRole("button", { name: "Edit" })).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "Edit" }));
    const box = screen.getByRole("textbox", { name: "Edit" });
    await userEvent.clear(box);
    await userEvent.type(box, "changed");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await settle();
    expect(onedit).toHaveBeenCalledWith(expect.objectContaining({ id: 1 }), "changed");
    expect(shown()[0]).toBe("changed");
    expect(screen.getByText("edited")).toBeTruthy();

    confirm.mockResolvedValueOnce(false);
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    await settle();
    expect(ondelete).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Delete this comment?", expect.objectContaining({ danger: true }));
    expect(shown()).toEqual(["note 2"]);
  });

  it("hears the record's channel: posted, changed and deleted elsewhere", async () => {
    const { unmount } = render(Comments, { of: async () => [comment(1)], channel: "invoices.1" });
    await settle();
    emit("invoices.1", "ElyraComment", { comment: comment(2, { body: "from the web" }), deleted: false });
    await settle();
    expect(shown()).toEqual(["note 1", "from the web"]);
    emit("invoices.1", "ElyraComment", { comment: comment(1, { body: "fixed" }), deleted: false });
    emit("invoices.1", "ElyraComment", { comment: comment(2), deleted: true });
    await settle();
    expect(shown()).toEqual(["fixed"]);
    unmount();
    expect(listeners_of("invoices.1")).toBe(0);
  });

  it("shows a comment as sending until it's sent, and keeps it if it fails", async () => {
    let fail;
    const onpost = vi.fn(() => new Promise((_, reject) => (fail = reject)));
    render(Comments, { of: async () => [], onpost });
    await settle();
    const box = screen.getByRole("textbox", { name: "Write a comment…" });
    await fireEvent.input(box, { target: { value: "hello" } });
    await userEvent.click(screen.getByRole("button", { name: "Post" }));
    await settle();
    expect(screen.getByText("Sending…")).toBeTruthy();
    fail(new Error("offline"));
    await settle();
    expect(screen.queryByText("Sending…")).toBeNull();
    expect(screen.getByRole("alert").textContent).toBe("offline");
    expect(box.value).toBe("hello");
  });

  it("shows what waits in the outbox, and reads again once it's sent", async () => {
    const of = vi.fn(async () => [comment(2, { body: "second" }), comment(1, { body: "first" })]);
    const offline = Object.assign(new Error("Saved — it will be sent"), { kind: "queued" });
    const onpost = vi.fn(async () => {
      throw offline;
    });
    const queued = [
      { id: 31, method: "PATCH", path: "/api/invoices/1/comments/1", body: { body: "first, changed" }, status: "pending" },
      { id: 32, method: "DELETE", path: "/api/invoices/1/comments/2", body: null, status: "pending" },
      { id: 33, method: "POST", path: "/api/invoices/1/comments", body: { body: "@[Ada](7) written offline" }, status: "pending" },
    ];
    const { rerender } = render(Comments, { of, onpost, onedit: vi.fn(), ondelete: vi.fn(), me: "7", queued });
    await settle();
    // The edit's text, the delete hidden, the post below; none to change meanwhile.
    expect(shown()).toEqual(["first, changed", "@Ada written offline"]);
    expect(screen.getAllByText("Waiting to be sent")).toHaveLength(2);
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();

    // Posted offline: saved, not put back in the box, no error.
    await userEvent.type(screen.getByRole("textbox", { name: "Write a comment…" }), "another");
    await userEvent.click(screen.getByRole("button", { name: "Post" }));
    await settle();
    expect(screen.getByRole("textbox", { name: "Write a comment…" }).value).toBe("");
    expect(screen.queryByRole("alert")).toBeNull();

    // Sent: gone from the outbox, the newest page read again.
    of.mockClear();
    await rerender({ queued: [] });
    await settle();
    expect(of).toHaveBeenCalledWith(null);

    // Refused once back: its reason, in place of waiting.
    await rerender({ queued: [{ ...queued[2], id: 34, status: "failed", error: "The invoice is gone." }] });
    await settle();
    expect(screen.getByText("The invoice is gone.")).toBeTruthy();
  });
});
