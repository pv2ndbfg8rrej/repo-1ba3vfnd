import { describe, expect, it, vi } from "vitest";
import { createMemoryHistory } from "vue-router";
import { ApiError, type CurrentUser } from "./api";
import { createAuthStore, type AuthApi } from "./auth";
import { createAppRouter } from "./router";
import { createSetupStore } from "./setup";

const viewer: CurrentUser = {
  id: "viewer",
  username: "viewer",
  display_name: "Viewer",
  email: null,
  roles: [],
  permissions: [],
  row_version: 1,
};

function client(currentUser: CurrentUser | null): AuthApi {
  return {
    getCurrentUser: currentUser
      ? vi.fn().mockResolvedValue(currentUser)
      : vi.fn().mockRejectedValue(new ApiError(401, null)),
    login: vi.fn(),
    logout: vi.fn(),
  };
}

function setup(required = false) {
  return createSetupStore({
    getSetupStatus: vi.fn().mockResolvedValue({ setup_required: required }),
  });
}

describe("router guards", () => {
  it("redirects first-run installations to setup", async () => {
    const router = createAppRouter({
      auth: createAuthStore(client(null)),
      setup: setup(true),
      history: createMemoryHistory(),
    });

    await router.push("/overview");
    await router.isReady();

    expect(router.currentRoute.value.name).toBe("setup");
  });

  it("uses the error state when setup status is unavailable", async () => {
    const router = createAppRouter({
      auth: createAuthStore(client(null)),
      setup: createSetupStore({
        getSetupStatus: vi.fn().mockRejectedValue(new ApiError(503, null)),
      }),
      history: createMemoryHistory(),
    });

    await router.push("/overview");
    await router.isReady();

    expect(router.currentRoute.value.name).toBe("error");
  });

  it("redirects anonymous users to login with their destination", async () => {
    const router = createAppRouter({
      auth: createAuthStore(client(null)),
      setup: setup(),
      history: createMemoryHistory(),
    });

    await router.push("/profile/sessions");
    await router.isReady();

    expect(router.currentRoute.value.name).toBe("login");
    expect(router.currentRoute.value.query.redirect).toBe("/profile/sessions");
  });

  it("routes missing permissions to the 403 page", async () => {
    const router = createAppRouter({
      auth: createAuthStore(client(viewer)),
      setup: setup(),
      history: createMemoryHistory(),
    });

    await router.push("/scripts");
    await router.isReady();

    expect(router.currentRoute.value.name).toBe("forbidden");
  });

  it("renders authenticated unknown paths through the 404 route", async () => {
    const router = createAppRouter({
      auth: createAuthStore(client(viewer)),
      setup: setup(),
      history: createMemoryHistory(),
    });

    await router.push("/missing-page");
    await router.isReady();

    expect(router.currentRoute.value.name).toBe("not-found");
  });
});
