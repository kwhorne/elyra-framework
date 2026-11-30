// @vitest-environment happy-dom
/**
 * The keys, shown (RFC 0085): a sheet of the shortcuts that work where the
 * focus is, on ⌘/ and ?, by the platform's names.
 */
import { describe, expect, it } from "vitest";

(globalThis as Record<string, unknown>).__ELYRA__ = { token: "test-token" };
const { keyText, registerShortcuts, registerCommands, shortcutsHere, showShortcuts, closeShortcuts, openCommandPalette } = await import("./index.js");

const sheet = () => document.querySelector('[role="dialog"][aria-label="Keyboard shortcuts"]');
const press = (target: EventTarget, init: KeyboardEventInit) => target.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));

describe("keyText", () => {
  it("writes a combination as the platform does", () => {
    expect(keyText("Mod+Shift+Z", true)).toBe("⇧⌘Z");
    expect(keyText("Mod+Shift+Z", false)).toBe("Ctrl+Shift+Z");
    expect(keyText("Alt+ArrowUp", true)).toBe("⌥↑");
    expect(keyText("Mod+d", false)).toBe("Ctrl+D");
    expect(keyText("F2", true)).toBe("F2");
    expect(keyText("Enter", false)).toBe("Enter");
  });
});

describe("the groups", () => {
  it("the focused element's nearest first, then the app's (a command's keys too), then the window's", () => {
    const outer = document.createElement("div");
    const inner = document.createElement("div");
    const field = document.createElement("button");
    inner.append(field);
    outer.append(inner);
    document.body.append(outer);
    const offs = [
      registerShortcuts("page", [{ keys: "Mod+S", label: "Save the page" }], { title: "This page", element: outer }),
      registerShortcuts("table", [{ keys: "Mod+D", label: "Fill down", when: "On a range" }], { title: "This table", element: inner }),
      registerShortcuts("app", [{ keys: "Mod+N", label: "New invoice" }]),
    ];
    registerCommands([{ id: "find", title: "Find in all lists", keys: "Mod+Shift+F", action: () => {} }]);
    const groups = shortcutsHere(field);
    expect(groups.map((g) => g.title)).toEqual(["This table", "This app", "Everywhere"]);
    expect(groups[1].items.map((i) => i.label)).toEqual(["New invoice", "Find in all lists"]);
    expect(groups[2].items.map((i) => i.label)).toEqual(["Show the keyboard shortcuts", "Open the command palette"]);
    // Elsewhere, no component's.
    expect(shortcutsHere(document.body).map((g) => g.title)).toEqual(["This app", "Everywhere"]);
    for (const off of offs) off();
    registerCommands([]);
    outer.remove();
    expect(shortcutsHere(document.body).map((g) => g.title)).toEqual(["Everywhere"]);
  });
});

describe("the sheet", () => {
  it("opens on ⌘/, lists by group, filters, and closes on Esc with the focus back", () => {
    const button = document.createElement("button");
    document.body.append(button);
    button.focus();
    const off = registerShortcuts("app", [
      { keys: "Mod+N", label: "New invoice" },
      { keys: ["Mod+Shift+Z", "Ctrl+Y"], label: "Redo" },
    ]);
    press(button, { key: "/", metaKey: true });
    const dialog = sheet()!;
    expect(dialog).toBeTruthy();
    expect([...dialog.querySelectorAll("h2")].map((h) => h.textContent)).toEqual(["This app", "Everywhere"]);
    expect([...dialog.querySelectorAll("dd")].map((d) => d.textContent)).toContain("New invoice");
    const input = dialog.querySelector("input")!;
    input.value = "redo";
    input.dispatchEvent(new Event("input"));
    expect([...dialog.querySelectorAll("dd")].map((d) => d.textContent)).toEqual(["Redo"]);
    expect(dialog.querySelectorAll("dt kbd")).toHaveLength(2);
    input.value = "nothing like it";
    input.dispatchEvent(new Event("input"));
    expect(dialog.textContent).toContain("No shortcut for “nothing like it”");
    press(input, { key: "Escape" });
    expect(sheet()).toBeNull();
    expect(document.activeElement).toBe(button);
    off();
    button.remove();
  });

  it("? opens it outside a field, and is a character in one", () => {
    const field = document.createElement("input");
    document.body.append(field);
    field.focus();
    press(field, { key: "?" });
    expect(sheet()).toBeNull();
    field.blur();
    press(document.body, { key: "?" });
    expect(sheet()).toBeTruthy();
    closeShortcuts();
    expect(sheet()).toBeNull();
    field.remove();
  });

  it("is in the palette, and the menu's item opens it", () => {
    registerCommands([{ id: "new", title: "New invoice", keys: "Mod+N", action: () => {} }]);
    openCommandPalette();
    const palette = document.querySelector(".elyra-cmdk-list")!;
    expect(palette.textContent).toContain("Keyboard shortcuts");
    expect(palette.querySelector(".elyra-cmdk-keys kbd")).toBeTruthy();
    press(document.activeElement!, { key: "Escape" });
    registerCommands([]);
    (globalThis as { __ELYRA_SHORTCUTS__?: () => void }).__ELYRA_SHORTCUTS__!();
    expect(sheet()).toBeTruthy();
    closeShortcuts();
    showShortcuts();
    expect(sheet()).toBeTruthy();
    closeShortcuts();
  });
});
