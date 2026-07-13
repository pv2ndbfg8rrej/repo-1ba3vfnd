import { afterEach, describe, expect, it, vi } from "vitest";
import { loadSystemStatus } from "./api";

afterEach(() => {
  vi.unstubAllGlobals();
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
});
