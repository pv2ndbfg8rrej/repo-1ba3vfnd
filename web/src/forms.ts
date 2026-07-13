export interface FieldErrors {
  [field: string]: string;
}

export function validateLogin(input: {
  username: string;
  password: string;
}): FieldErrors {
  const errors: FieldErrors = {};
  if (!input.username.trim()) {
    errors.username = "请输入用户名";
  } else if (input.username.length > 64) {
    errors.username = "用户名不能超过 64 个字符";
  }
  if (!input.password) {
    errors.password = "请输入密码";
  } else if (input.password.length < 8) {
    errors.password = "密码至少需要 8 个字符";
  }
  return errors;
}

export function validateSetup(input: {
  setupToken: string;
  username: string;
  displayName: string;
  password: string;
  confirmPassword: string;
}): FieldErrors {
  const errors = validateLogin(input);
  if (!input.setupToken.trim()) {
    errors.setupToken = "请输入部署时生成的 Setup Token";
  }
  if (!input.displayName.trim()) {
    errors.displayName = "请输入显示名称";
  } else if (input.displayName.length > 100) {
    errors.displayName = "显示名称不能超过 100 个字符";
  }
  if (input.password.length > 0 && input.password.length < 12) {
    errors.password = "管理员密码至少需要 12 个字符";
  }
  if (input.password !== input.confirmPassword) {
    errors.confirmPassword = "两次输入的密码不一致";
  }
  return errors;
}
