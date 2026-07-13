import type { CurrentUser } from "./api";

export type RoleName = "Viewer" | "Operator" | "Maintainer" | "Admin";

const rolePermissions: Record<RoleName, readonly string[]> = {
  Viewer: ["scripts.read", "schedules.read", "runs.read"],
  Operator: [
    "scripts.read",
    "schedules.read",
    "runs.read",
    "runs.start",
    "runs.cancel",
  ],
  Maintainer: [
    "scripts.read",
    "scripts.write",
    "schedules.read",
    "schedules.write",
    "runs.read",
    "runs.start",
    "runs.cancel",
    "env.read",
    "secrets.write",
    "sources.read",
    "sources.write",
    "sources.sync",
    "imports.manage",
  ],
  Admin: ["*"],
};

export function permissionsForRoles(roles: readonly string[]): Set<string> {
  const permissions = new Set<string>();
  for (const role of roles) {
    const normalized = role.toLowerCase();
    const knownRole = (Object.keys(rolePermissions) as RoleName[]).find(
      (name) => name.toLowerCase() === normalized,
    );
    if (knownRole) {
      rolePermissions[knownRole].forEach((permission) =>
        permissions.add(permission),
      );
    }
  }
  return permissions;
}

export function hasPermission(
  user: CurrentUser | null,
  permission?: string,
): boolean {
  if (!permission) {
    return true;
  }
  if (!user) {
    return false;
  }
  const permissions = new Set([
    ...user.permissions,
    ...permissionsForRoles(user.roles),
  ]);
  return permissions.has("*") || permissions.has(permission);
}
