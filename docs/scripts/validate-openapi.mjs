import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import YAML from "yaml";

const docsDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const contractPath = path.join(docsDir, "design", "openapi.yaml");
const document = YAML.parse(fs.readFileSync(contractPath, "utf8"));
const errors = [];
const methods = new Set(["get", "post", "put", "patch", "delete", "options", "head", "trace"]);
const mutatingMethods = new Set(["post", "put", "patch", "delete"]);
const csrfExempt = new Set(["POST /auth/login", "POST /setup/admin"]);
const permissions = new Set([
  "users.manage",
  "roles.manage",
  "scripts.read",
  "scripts.write",
  "schedules.read",
  "schedules.write",
  "runs.read",
  "runs.start",
  "runs.cancel",
  "env.read",
  "env.write",
  "secrets.write",
  "sources.read",
  "sources.write",
  "sources.sync",
  "audit.read",
  "settings.manage",
  "backups.manage",
  "imports.manage"
]);

function fail(message) {
  errors.push(message);
}

function resolvePointer(ref) {
  if (!ref.startsWith("#/")) {
    fail(`Only local references are allowed: ${ref}`);
    return;
  }

  let value = document;
  for (const token of ref.slice(2).split("/")) {
    const key = token.replaceAll("~1", "/").replaceAll("~0", "~");
    if (value === null || typeof value !== "object" || !(key in value)) {
      fail(`Missing local reference: ${ref}`);
      return;
    }
    value = value[key];
  }
}

function visit(value) {
  if (Array.isArray(value)) {
    value.forEach(visit);
    return;
  }
  if (value === null || typeof value !== "object") {
    return;
  }
  if (typeof value.$ref === "string") {
    resolvePointer(value.$ref);
  }
  Object.values(value).forEach(visit);
}

visit(document);

const securitySchemes = new Set(Object.keys(document.components?.securitySchemes ?? {}));
const schemeDefinitions = document.components?.securitySchemes ?? {};
const declaredTags = new Set((document.tags ?? []).map((tag) => tag.name));
const operationIds = new Set();
let operationCount = 0;

for (const [route, pathItem] of Object.entries(document.paths ?? {})) {
  for (const [method, operation] of Object.entries(pathItem)) {
    if (!methods.has(method)) {
      continue;
    }

    operationCount += 1;
    const label = `${method.toUpperCase()} ${route}`;
    if (!operation.operationId) {
      fail(`${label} is missing operationId`);
    } else if (operationIds.has(operation.operationId)) {
      fail(`Duplicate operationId: ${operation.operationId}`);
    } else {
      operationIds.add(operation.operationId);
    }

    for (const tag of operation.tags ?? []) {
      if (!declaredTags.has(tag)) {
        fail(`${label} uses undeclared tag: ${tag}`);
      }
    }

    if (operation["x-permission"] && !permissions.has(operation["x-permission"])) {
      fail(`${label} uses unknown permission: ${operation["x-permission"]}`);
    }

    const security = operation.security ?? document.security ?? [];
    for (const requirement of security) {
      for (const scheme of Object.keys(requirement)) {
        if (!securitySchemes.has(scheme)) {
          fail(`${label} uses missing security scheme: ${scheme}`);
        }
      }
    }
    if (
      operation["x-permission"] &&
      !security.some((requirement) => "sessionCookie" in requirement)
    ) {
      fail(`${label} declares a permission without sessionCookie security`);
    }

    if (mutatingMethods.has(method) && !csrfExempt.has(label)) {
      const hasCookieAndCsrf = security.some(
        (requirement) => "sessionCookie" in requirement && "csrfToken" in requirement
      );
      if (!hasCookieAndCsrf) {
        fail(`${label} must require sessionCookie and csrfToken`);
      }
    }

    if (label === "POST /setup/admin") {
      const hasSetupToken = security.some((requirement) => "setupToken" in requirement);
      if (!hasSetupToken) {
        fail(`${label} must require setupToken`);
      }
    }

    const parameters = [...(pathItem.parameters ?? []), ...(operation.parameters ?? [])];
    const usesIfMatch = parameters.some(
      (parameter) => parameter.$ref === "#/components/parameters/IfMatch"
    );
    if (usesIfMatch) {
      if (!operation.responses?.["412"]) {
        fail(`${label} must document stale If-Match as 412`);
      }
      if (!operation.responses?.["428"]) {
        fail(`${label} must document missing If-Match as 428`);
      }
    }

    const placeholders = [...route.matchAll(/\{([^}]+)\}/g)].map((match) => match[1]);
    for (const placeholder of placeholders) {
      const declared = parameters.some((parameter) => {
        if (parameter.name === placeholder && parameter.in === "path") {
          return true;
        }
        if (!parameter.$ref) {
          return false;
        }
        const componentName = parameter.$ref.split("/").at(-1);
        const component = document.components?.parameters?.[componentName];
        return component?.name === placeholder && component?.in === "path";
      });
      if (!declared) {
        fail(`${label} is missing path parameter declaration for ${placeholder}`);
      }
    }
  }
}

for (const [method, route] of [
  ["get", "/setup/status"],
  ["post", "/setup/admin"],
  ["post", "/scripts/{scriptId}/versions"]
]) {
  if (!document.paths?.[route]?.[method]) {
    fail(`Missing required operation: ${method.toUpperCase()} ${route}`);
  }
}

for (const [scheme, expected] of Object.entries({
  sessionCookie: { type: "apiKey", in: "cookie", name: "panel_session" },
  csrfToken: { type: "apiKey", in: "header", name: "X-CSRF-Token" },
  setupToken: { type: "apiKey", in: "header", name: "X-Setup-Token" }
})) {
  const actual = schemeDefinitions[scheme];
  for (const [key, value] of Object.entries(expected)) {
    if (actual?.[key] !== value) {
      fail(`${scheme} must declare ${key}: ${value}`);
    }
  }
}
if (document.components?.responses?.VersionConflict) {
  fail("VersionConflict response must not exist; stale writes use 412");
}

const run = document.components?.schemas?.Run;
for (const field of [
  "runtime_profile_id",
  "internal_allowlist",
  "timeout_seconds",
  "retry_policy",
  "resource_limits"
]) {
  if (!run?.required?.includes(field) || !run?.properties?.[field]) {
    fail(`Run must freeze required field: ${field}`);
  }
}

const systemSettings = document.components?.schemas?.SystemSettings;
const updateSystemSettings = document.components?.schemas?.UpdateSystemSettingsRequest;
if (
  systemSettings?.properties?.audit_retention_days ||
  updateSystemSettings?.properties?.audit_retention_days
) {
  fail("MVP audit retention must not be configurable");
}
if (document.paths?.["/audit-events"]?.delete) {
  fail("MVP audit events are retained and must not expose DELETE");
}

if (errors.length > 0) {
  console.error(errors.map((error) => `- ${error}`).join("\n"));
  process.exit(1);
}

console.log(
  `Validated ${operationCount} operations, ${operationIds.size} unique operationIds, local refs, permissions, security, CSRF, preconditions, setup, Run snapshots, and audit retention.`
);
