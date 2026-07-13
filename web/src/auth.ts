import { reactive, readonly } from "vue";
import { ApiError, api, type CurrentUser } from "./api";

export interface AuthApi {
  getCurrentUser: () => Promise<CurrentUser>;
  login: (username: string, password: string) => Promise<{ user: CurrentUser }>;
  logout: () => Promise<void>;
}

export type AuthStatus =
  | "idle"
  | "loading"
  | "authenticated"
  | "anonymous"
  | "error";

export function createAuthStore(client: AuthApi = api) {
  const state = reactive<{
    status: AuthStatus;
    user: CurrentUser | null;
    error: string;
  }>({
    status: "idle",
    user: null,
    error: "",
  });

  async function bootstrap(force = false): Promise<void> {
    if (!force && state.status !== "idle" && state.status !== "error") {
      return;
    }
    state.status = "loading";
    state.error = "";
    try {
      state.user = await client.getCurrentUser();
      state.status = "authenticated";
    } catch (error) {
      state.user = null;
      if (error instanceof ApiError && error.status === 401) {
        state.status = "anonymous";
        return;
      }
      state.status = "error";
      state.error =
        error instanceof Error ? error.message : "无法验证登录状态";
    }
  }

  async function login(username: string, password: string): Promise<void> {
    const response = await client.login(username, password);
    state.user = response.user;
    state.status = "authenticated";
    state.error = "";
  }

  async function logout(): Promise<void> {
    try {
      await client.logout();
    } finally {
      state.user = null;
      state.status = "anonymous";
    }
  }

  function replaceUser(user: CurrentUser): void {
    state.user = user;
    state.status = "authenticated";
  }

  function reset(): void {
    state.user = null;
    state.status = "idle";
    state.error = "";
  }

  return {
    state: readonly(state),
    bootstrap,
    login,
    logout,
    replaceUser,
    reset,
  };
}

export const authStore = createAuthStore();
export type AuthStore = ReturnType<typeof createAuthStore>;
