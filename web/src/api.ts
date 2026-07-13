export interface Problem {
  type: string;
  title: string;
  status: number;
  code: string;
  detail?: string;
  instance?: string;
  request_id: string;
  violations?: Array<{
    field: string;
    code: string;
    message: string;
  }>;
}

export class ApiError extends Error {
  readonly status: number;
  readonly problem: Problem | null;

  constructor(status: number, problem: Problem | null) {
    super(
      problem?.detail ??
        problem?.title ??
        `API request failed with status ${status}`,
    );
    this.name = "ApiError";
    this.status = status;
    this.problem = problem;
  }
}

export interface CurrentUser {
  id: string;
  username: string;
  display_name: string;
  email: string | null;
  roles: readonly string[];
  permissions: readonly string[];
  row_version: number;
}

export interface SetupStatus {
  setup_required: boolean;
}

export interface LoginResponse {
  user: CurrentUser;
  csrf_token: string;
}

export interface Session {
  id: string;
  source_ip: string | null;
  user_agent: string | null;
  created_at: string;
  last_seen_at: string;
  expires_at: string;
  current: boolean;
}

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

type RequestOptions = RequestInit & {
  etag?: string;
  idempotencyKey?: string;
};

const writeMethods = new Set(["POST", "PUT", "PATCH", "DELETE"]);

export function readCookie(name: string): string | null {
  if (typeof document === "undefined") {
    return null;
  }
  const prefix = `${encodeURIComponent(name)}=`;
  const cookie = document.cookie
    .split(";")
    .map((part) => part.trim())
    .find((part) => part.startsWith(prefix));
  return cookie ? decodeURIComponent(cookie.slice(prefix.length)) : null;
}

export function etagForRowVersion(rowVersion: number): string {
  return `W/"${rowVersion}"`;
}

export function newIdempotencyKey(): string {
  return crypto.randomUUID();
}

function isProblem(value: unknown): value is Problem {
  if (!value || typeof value !== "object") {
    return false;
  }
  const candidate = value as Partial<Problem>;
  return (
    typeof candidate.title === "string" &&
    typeof candidate.status === "number" &&
    typeof candidate.code === "string"
  );
}

async function parseProblem(response: Response): Promise<Problem | null> {
  const contentType = response.headers.get("content-type") ?? "";
  if (!contentType.includes("json")) {
    return null;
  }
  try {
    const body: unknown = await response.json();
    return isProblem(body) ? body : null;
  } catch {
    return null;
  }
}

export async function request<T>(
  path: string,
  options: RequestOptions = {},
): Promise<T> {
  const method = (options.method ?? "GET").toUpperCase();
  const headers = new Headers(options.headers);
  headers.set("Accept", "application/json");

  if (options.body && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  if (writeMethods.has(method)) {
    const csrfToken = readCookie("panel_csrf");
    if (csrfToken) {
      headers.set("X-CSRF-Token", csrfToken);
    }
  }
  if (options.etag) {
    headers.set("If-Match", options.etag);
  }
  if (options.idempotencyKey) {
    headers.set("Idempotency-Key", options.idempotencyKey);
  }

  const response = await fetch(path, {
    ...options,
    method,
    headers,
    credentials: "same-origin",
  });
  if (!response.ok) {
    throw new ApiError(response.status, await parseProblem(response));
  }
  if (response.status === 204) {
    return undefined as T;
  }
  const body = await response.text();
  return (body ? JSON.parse(body) : undefined) as T;
}

export const api = {
  getSetupStatus: () => request<SetupStatus>("/api/v1/setup/status"),
  createInitialAdmin: (
    input: { username: string; display_name: string; password: string },
    setupToken: string,
  ) =>
    request<void>("/api/v1/setup/admin", {
      method: "POST",
      headers: { "X-Setup-Token": setupToken },
      body: JSON.stringify(input),
      idempotencyKey: newIdempotencyKey(),
    }),
  login: (username: string, password: string) =>
    request<LoginResponse>("/api/v1/auth/login", {
      method: "POST",
      body: JSON.stringify({ username, password }),
    }),
  logout: () =>
    request<void>("/api/v1/auth/logout", {
      method: "POST",
    }),
  getCurrentUser: () => request<CurrentUser>("/api/v1/me"),
  updateCurrentUser: (
    input: { display_name?: string; email?: string | null },
    rowVersion: number,
  ) =>
    request<CurrentUser>("/api/v1/me", {
      method: "PATCH",
      body: JSON.stringify(input),
      etag: etagForRowVersion(rowVersion),
    }),
  getSessions: () =>
    request<{ items: Session[] }>("/api/v1/me/sessions"),
  revokeSession: (id: string) =>
    request<void>(`/api/v1/me/sessions/${encodeURIComponent(id)}`, {
      method: "DELETE",
    }),
};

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
