import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  etagForRowVersion,
  loadSystemStatus,
  request,
} from "./api";

afterEach(() => {
  vi.unstubAllGlobals();
  document.cookie = "panel_csrf=; Max-Age=0; path=/";
});

describe("loadSystemStatus", () => {
  it("loads health and capabilities together", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        new Response(
          JSON.stringify({ status: "ok", version: "0.1.0", database: "ok" }),
        ),
      )
      .mockResolvedValueOnce(
        new Response(
          JSON.stringify({
            architecture: "x86_64",
            deployment_profile: "portable_worker",
            network_modes: {},
            runtimes: [],
          }),
        ),
      );
    vi.stubGlobal("fetch", fetchMock);

    const status = await loadSystemStatus();

    expect(status.health.status).toBe("ok");
    expect(status.capabilities.deployment_profile).toBe("portable_worker");
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("rejects non-success responses", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(new Response(null, { status: 503 })),
    );

    await expect(loadSystemStatus()).rejects.toThrow("status 503");
  });

  it("sends credentials and CSRF, If-Match, and idempotency headers", async () => {
    document.cookie = "panel_csrf=csrf%20value; path=/";
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ ok: true }), {
        headers: { "Content-Type": "application/json" },
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    await request("/api/v1/me", {
      method: "PATCH",
      body: JSON.stringify({ display_name: "Ada" }),
      etag: etagForRowVersion(7),
      idempotencyKey: "018f3000-0000-7000-8000-000000000001",
    });

    const [, options] = fetchMock.mock.calls[0] as [string, RequestInit];
    const headers = new Headers(options.headers);
    expect(options.credentials).toBe("same-origin");
    expect(headers.get("X-CSRF-Token")).toBe("csrf value");
    expect(headers.get("If-Match")).toBe('W/"7"');
    expect(headers.get("Idempotency-Key")).toBe(
      "018f3000-0000-7000-8000-000000000001",
    );
  });

  it.each([401, 403])("parses Problem responses for status %s", async (status) => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(
          JSON.stringify({
            type: "about:blank",
            title: status === 401 ? "Unauthorized" : "Forbidden",
            status,
            code: status === 401 ? "unauthorized" : "forbidden",
            detail: "Access denied",
            request_id: "request-1",
          }),
          {
            status,
            headers: { "Content-Type": "application/problem+json" },
          },
        ),
      ),
    );

    const error = await request("/api/v1/me").catch(
      (cause: unknown) => cause,
    );

    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).status).toBe(status);
    expect((error as ApiError).problem?.code).toBe(
      status === 401 ? "unauthorized" : "forbidden",
    );
  });
});
