/** Watch (RFC 0094): a record watched, and how many watch it. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Watch from "./Watch.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};

describe("Watch", () => {
  it("reads, watches and stops, the count from the answer", async () => {
    const of = vi.fn(async () => ({ watching: false, count: 2 }));
    const onwatch = vi.fn(async (on) => ({ watching: on, count: on ? 3 : 2 }));
    render(Watch, { of, onwatch });
    await settle();
    const button = screen.getByRole("button", { name: "Watch" });
    expect(button.getAttribute("aria-pressed")).toBe("false");
    expect(screen.getByText("2 watching")).toBeTruthy();
    await userEvent.click(button);
    await settle();
    expect(onwatch).toHaveBeenCalledWith(true);
    expect(screen.getByRole("button", { name: "Watching" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText("3 watching")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Watching" }));
    await settle();
    expect(onwatch).toHaveBeenLastCalledWith(false);
    expect(screen.getByText("2 watching")).toBeTruthy();
  });

  it("puts it back when the write fails, and says why", async () => {
    const onwatch = vi.fn(async () => {
      throw new Error("You may not see it.");
    });
    render(Watch, { of: async () => ({ watching: false, count: 0 }), onwatch });
    await settle();
    expect(screen.queryByText(/watching/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Watch" }));
    await settle();
    const button = screen.getByRole("button", { name: "Watch" });
    expect(button.getAttribute("aria-pressed")).toBe("false");
    expect(button.getAttribute("title")).toBe("You may not see it.");
  });

  it("reads again when `watch` changes; without onwatch, it's only shown", async () => {
    const of = vi.fn(async () => ({ watching: true, count: 1 }));
    const { rerender } = render(Watch, { of, watch: 1 });
    await settle();
    expect(screen.getByRole("button", { name: "Watching" }).disabled).toBe(true);
    await rerender({ watch: 2 });
    await settle();
    expect(of).toHaveBeenCalledTimes(2);
  });
});
