import { reactive, readonly } from "vue";
import { api, type SetupStatus } from "./api";

export interface SetupApi {
  getSetupStatus: () => Promise<SetupStatus>;
}

export function createSetupStore(client: SetupApi = api) {
  const state = reactive<{
    status: "idle" | "loading" | "ready" | "error";
    required: boolean;
    error: string;
  }>({
    status: "idle",
    required: false,
    error: "",
  });

  async function bootstrap(force = false): Promise<void> {
    if (!force && state.status === "ready") {
      return;
    }
    state.status = "loading";
    state.error = "";
    try {
      const result = await client.getSetupStatus();
      state.required = result.setup_required;
      state.status = "ready";
    } catch (error) {
      state.status = "error";
      state.error =
        error instanceof Error ? error.message : "无法读取初始化状态";
      throw error;
    }
  }

  function markComplete(): void {
    state.required = false;
    state.status = "ready";
  }

  return { state: readonly(state), bootstrap, markComplete };
}

export const setupStore = createSetupStore();
export type SetupStore = ReturnType<typeof createSetupStore>;
