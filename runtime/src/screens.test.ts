/** The screens, and placing a window on one (RFC 0113). */
import { decode } from "@msgpack/msgpack";
import { afterEach, describe, expect, it, vi } from "vitest";
import { okResponse, stubFetch } from "./test-support.js";

(globalThis as Record<string, unknown>).__ELYRA__ = { token: "test-token" };
const { appWindow } = await import("./index.js");

afterEach(() => {
  vi.unstubAllGlobals();
});

const laptop = { id: "1", name: "Built-in", primary: true, current: true, width: 1440, height: 900, scale: 2 };

describe("screens", () => {
  it("lists them, and says where the window is", async () => {
    const placement = { screen: "1", x: 30, y: 50, fill: false };
    const calls = stubFetch(() => okResponse({ screens: [laptop], placement }));
    expect(await appWindow.screens()).toEqual([laptop]);
    expect(await appWindow.placement()).toEqual(placement);
    expect(new Set(calls.map((c) => c.url))).toEqual(new Set(["elyra://localhost/__window/screens"]));
  });

  it("moves the window to one", async () => {
    const calls = stubFetch(() => okResponse(true));
    expect(await appWindow.place({ screen: "other", fill: true })).toBe(true);
    expect(calls[0]!.url).toBe("elyra://localhost/__window/place");
    expect(decode(calls[0]!.init!.body as Uint8Array)).toEqual({ screen: "other", fill: true });
  });
});
