/**
 * A list's saved views (RFC 0076): the `/__views/*` bridge. The shell keeps
 * them on a server or on the machine; the runtime sends the same.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { decode } from "@msgpack/msgpack";
import { errorResponse, okResponse, stubFetch } from "./test-support.js";

(globalThis as Record<string, unknown>).__ELYRA__ = { token: "test-token" };

const { views, ValidationError } = await import("./index.js");

const bodyOf = (call: { init?: RequestInit } | undefined): unknown => decode(call?.init?.body as Uint8Array);

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("views", () => {
  it("lists a list's views", async () => {
    const answer = { data: [{ id: "1", name: "Open", shared: true, mine: false, owner: "Ada", editable: false }], can_share: false, server: true };
    const calls = stubFetch(() => okResponse(answer));
    expect(await views.list("invoices")).toEqual(answer);
    expect(calls[0]!.url).toBe("elyra://localhost/__views/list");
    expect(bodyOf(calls[0])).toEqual({ list: "invoices" });
  });

  it("saves a view's own keys, shared or not; nothing else", async () => {
    const calls = stubFetch(() => okResponse({ id: "2", name: "Large" }));
    await views.save("invoices", { name: "Large", sort: "amount", direction: "desc", filters: null, id: "x" } as never, { shared: true });
    expect(bodyOf(calls[0])).toEqual({ list: "invoices", name: "Large", view: { sort: "amount", direction: "desc" }, shared: true });
  });

  it("updates only what changes: a name, the view, its sharing", async () => {
    const calls = stubFetch(() => okResponse({ id: "2", name: "Big" }));
    await views.update("invoices", "2", { name: "Big" });
    await views.update("invoices", "2", { shared: false });
    expect(bodyOf(calls[0])).toEqual({ list: "invoices", id: "2", name: "Big" });
    expect(bodyOf(calls[1])).toEqual({ list: "invoices", id: "2", shared: false });
  });

  it("a name taken comes back as a ValidationError, per field", async () => {
    stubFetch(() => errorResponse(JSON.stringify({ name: ["A view of this list has that name."] }), "validation"));
    const error = await views.save("invoices", { name: "Open" }).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ValidationError);
    expect((error as InstanceType<typeof ValidationError>).errors.name).toEqual(["A view of this list has that name."]);
  });

  it("removes one", async () => {
    const calls = stubFetch(() => okResponse(null));
    await views.remove("invoices", "2");
    expect(calls[0]!.url).toBe("elyra://localhost/__views/remove");
    expect(bodyOf(calls[0])).toEqual({ list: "invoices", id: "2" });
  });
});
