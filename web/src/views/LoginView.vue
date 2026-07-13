<script setup lang="ts">
import { reactive, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { ApiError } from "../api";
import { authStore } from "../auth";
import { validateLogin, type FieldErrors } from "../forms";

const form = reactive({ username: "", password: "" });
const errors = ref<FieldErrors>({});
const submitError = ref("");
const submitting = ref(false);
const route = useRoute();
const router = useRouter();

async function submit(): Promise<void> {
  errors.value = validateLogin(form);
  if (Object.keys(errors.value).length > 0) {
    return;
  }
  submitting.value = true;
  submitError.value = "";
  try {
    await authStore.login(form.username.trim(), form.password);
    const redirect =
      typeof route.query.redirect === "string"
        ? route.query.redirect
        : "/overview";
    await router.push(redirect);
  } catch (error) {
    if (
      error instanceof ApiError &&
      (error.status === 401 || error.status === 403)
    ) {
      submitError.value = "用户名或密码不正确";
    } else if (error instanceof ApiError && error.status === 423) {
      submitError.value = "账户暂时锁定，请稍后重试";
    } else if (error instanceof ApiError && error.status === 429) {
      submitError.value = "尝试次数过多，请稍后重试";
    } else {
      submitError.value =
        error instanceof Error ? error.message : "登录失败";
    }
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <form novalidate @submit.prevent="submit">
    <div class="form-heading">
      <span class="eyebrow">WELCOME BACK</span>
      <h2>登录控制台</h2>
      <p>Session Cookie 由浏览器安全管理，不会暴露给前端脚本。</p>
    </div>
    <div
      v-if="route.query.setup === 'complete'"
      class="notice success"
      role="status"
    >
      管理员已创建，请登录。
    </div>
    <div v-if="submitError" class="notice danger" role="alert">
      {{ submitError }}
    </div>
    <label class="field">
      <span>用户名</span>
      <input
        v-model="form.username"
        name="username"
        autocomplete="username"
        maxlength="64"
        :aria-invalid="Boolean(errors.username)"
        aria-describedby="username-error"
      />
      <small id="username-error" class="field-error">
        {{ errors.username }}
      </small>
    </label>
    <label class="field">
      <span>密码</span>
      <input
        v-model="form.password"
        name="password"
        type="password"
        autocomplete="current-password"
        :aria-invalid="Boolean(errors.password)"
        aria-describedby="password-error"
      />
      <small id="password-error" class="field-error">
        {{ errors.password }}
      </small>
    </label>
    <button
      class="button primary full"
      type="submit"
      :disabled="submitting"
    >
      {{ submitting ? "正在登录…" : "登录" }}
    </button>
  </form>
</template>
