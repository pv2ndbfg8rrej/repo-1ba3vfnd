export interface Health {
  status: string;
  version: string;
  database: string;
}

export type ScriptLanguage =
  | "shell"
  | "python"
  | "javascript"
  | "typescript";

export interface NetworkCapability {
  supported: boolean;
  enforcement: string;
  reason: string | null;
}

export interface RuntimeCapability {
  language: ScriptLanguage;
  available: boolean;
}

export interface SystemCapabilities {
  architecture: string;
  deployment_profile: string;
  network_modes: Record<string, NetworkCapability>;
  runtimes: RuntimeCapability[];
}

async function request<T>(path: string): Promise<T> {
  const response = await fetch(path, {
    headers: { Accept: "application/json" },
  });
  if (!response.ok) {
    throw new Error(`API request failed with status ${response.status}`);
  }
  return (await response.json()) as T;
}

export async function loadSystemStatus(): Promise<{
  health: Health;
  capabilities: SystemCapabilities;
}> {
  const [health, capabilities] = await Promise.all([
    request<Health>("/api/v1/system/health"),
    request<SystemCapabilities>("/api/v1/system/capabilities"),
  ]);
  return { health, capabilities };
}
