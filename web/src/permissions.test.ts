import { describe, expect, it } from "vitest";
import type { CurrentUser } from "./api";
import { navigationForUser } from "./navigation";
import { hasPermission, permissionsForRoles } from "./permissions";

function user(role: string): CurrentUser {
  return {
    id: role,
    username: role.toLowerCase(),
    display_name: role,
    email: null,
    roles: [role],
    permissions: [],
    row_version: 1,
  };
}

describe("role permissions and navigation", () => {
  it("builds the expected role hierarchy", () => {
    expect(permissionsForRoles(["Viewer"]).has("runs.start")).toBe(false);
    expect(permissionsForRoles(["Operator"]).has("runs.start")).toBe(true);
    expect(permissionsForRoles(["Maintainer"]).has("sources.write")).toBe(true);
    expect(hasPermission(user("Admin"), "users.manage")).toBe(true);
  });

  it("hides navigation groups the user cannot access", () => {
    const viewerLabels = navigationForUser(user("Viewer")).flatMap((group) =>
      group.items.map((item) => item.label),
    );
    const maintainerLabels = navigationForUser(user("Maintainer")).flatMap(
      (group) => group.items.map((item) => item.label),
    );
    const adminLabels = navigationForUser(user("Admin")).flatMap((group) =>
      group.items.map((item) => item.label),
    );

    expect(viewerLabels).toContain("脚本");
    expect(viewerLabels).not.toContain("环境变量");
    expect(maintainerLabels).toContain("Git 仓库");
    expect(maintainerLabels).not.toContain("用户与角色");
    expect(adminLabels).toContain("用户与角色");
  });
});
