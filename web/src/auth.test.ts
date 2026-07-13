import { describe, expect, it, vi } from "vitest";
import { ApiError, type CurrentUser } from "./api";
import { createAuthStore, type AuthApi } from "./auth";

const user: CurrentUser = {
  id: "018f3000-0000-7000-8000-000000000001",
  username: "ada",
  display_name: "Ada",
  email: null,
  roles: ["Maintainer"],
  permissions: ["scripts.read"],
  row_version: 1,
};

function authApi(overrides: Partial<AuthApi> = {}): AuthApi {
  return {
    getCurrentUser: vi.fn().mockResolvedValue(user),
    login: vi.fn().mockResolvedValue({ user }),
    logout: vi.fn().mockResolvedValue(undefined),
    ...overrides,
  };
}

describe("auth bootstrap", () => {
  it("loads the current user once", async () => {
    const client = authApi();
    const store = createAuthStore(client);

    await store.bootstrap();
    await store.bootstrap();

    expect(store.state.status).toBe("authenticated");
    expect(store.state.user?.username).toBe("ada");
    expect(client.getCurrentUser).toHaveBeenCalledTimes(1);
  });

  it("treats a 401 as an anonymous session", async () => {
    const store = createAuthStore(
      authApi({
        getCurrentUser: vi.fn().mockRejectedValue(new ApiError(401, null)),
      }),
    );

    await store.bootstrap();

    expect(store.state.status).toBe("anonymous");
    expect(store.state.user).toBeNull();
  });

  it("retains a non-auth bootstrap error", async () => {
    const store = createAuthStore(
      authApi({
        getCurrentUser: vi.fn().mockRejectedValue(new ApiError(503, null)),
      }),
    );

    await store.bootstrap();

    expect(store.state.status).toBe("error");
    expect(store.state.error).toContain("503");
  });
});
