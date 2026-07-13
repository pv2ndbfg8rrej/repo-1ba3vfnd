import { describe, expect, it } from "vitest";
import { validateLogin, validateSetup } from "./forms";

describe("login validation", () => {
  it("requires a username and an eight-character password", () => {
    expect(validateLogin({ username: "", password: "short" })).toEqual({
      username: "请输入用户名",
      password: "密码至少需要 8 个字符",
    });
  });

  it("accepts valid credentials", () => {
    expect(
      validateLogin({ username: "operator", password: "password" }),
    ).toEqual({});
  });
});

describe("setup validation", () => {
  it("requires the token, identity, strong password, and confirmation", () => {
    const errors = validateSetup({
      setupToken: "",
      username: "",
      displayName: "",
      password: "password",
      confirmPassword: "different",
    });

    expect(errors.setupToken).toBeTruthy();
    expect(errors.username).toBeTruthy();
    expect(errors.displayName).toBeTruthy();
    expect(errors.password).toContain("12");
    expect(errors.confirmPassword).toBeTruthy();
  });

  it("accepts complete setup input", () => {
    expect(
      validateSetup({
        setupToken: "setup-token",
        username: "admin",
        displayName: "Administrator",
        password: "correct horse battery staple",
        confirmPassword: "correct horse battery staple",
      }),
    ).toEqual({});
  });
});
