<script setup lang="ts">
import { reactive, ref } from "vue";
import { useRouter } from "vue-router";
import { ApiError, api } from "../api";
import { authStore } from "../auth";
import { validateSetup, type FieldErrors } from "../forms";
import { setupStore } from "../setup";

const form = reactive({
  setupToken: "",
  username: "",
  displayName: "",
  password: "",
  confirmPassword: "",
});
const errors = ref<FieldErrors>({});
const submitError = ref("");
const submitting = ref(false);
const router = useRouter();

async function submit(): Promise<void> {
  errors.value = validateSetup(form);
  if (Object.keys(errors.value).length > 0) {
    return;
  }
  submitting.value = true;
  submitError.value = "";
  try {
    await api.createInitialAdmin(
      {
        username: form.username.trim(),
        display_name: form.displayName.trim(),
        password: form.password,
      },
      form.setupToken.trim(),
    );
    setupStore.markComplete();
    authStore.reset();
    await router.push({ name: "login", query: { setup: "complete" } });
  } catch (error) {
    submitError.value =
      error instanceof ApiError &&
      (error.status === 401 || error.status === 403)
        ? "Setup Token 无效或已失效"
        : error instanceof Error
          ? error.message
          : "初始化失败";
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <form novalidate @submit.prevent="submit">
    <div class="form-heading">
      <span class="eyebrow">ADMIN BOOTSTRAP</span>
      <h2>管理员信息</h2>
      <p>请使用独立管理员账户，密码至少 12 个字符。</p>
    </div>
    <div v-if="submitError" class="notice danger" role="alert">
      {{ submitError }}
    </div>
    <label class="field">
      <span>Setup Token</span>
      <input
        v-model="form.setupToken"
        type="password"
        autocomplete="off"
        :aria-invalid="Boolean(errors.setupToken)"
      />
      <small class="field-error">{{ errors.setupToken }}</small>
    </label>
    <div class="form-grid">
      <label class="field">
        <span>用户名</span>
        <input
          v-model="form.username"
          autocomplete="username"
          maxlength="64"
          :aria-invalid="Boolean(errors.username)"
        />
        <small class="field-error">{{ errors.username }}</small>
      </label>
      <label class="field">
        <span>显示名称</span>
        <input
          v-model="form.displayName"
          autocomplete="name"
          maxlength="100"
          :aria-invalid="Boolean(errors.displayName)"
        />
        <small class="field-error">{{ errors.displayName }}</small>
      </label>
    </div>
    <div class="form-grid">
      <label class="field">
        <span>密码</span>
        <input
          v-model="form.password"
          type="password"
          autocomplete="new-password"
          :aria-invalid="Boolean(errors.password)"
        />
        <small class="field-error">{{ errors.password }}</small>
      </label>
      <label class="field">
        <span>确认密码</span>
        <input
          v-model="form.confirmPassword"
          type="password"
          autocomplete="new-password"
          :aria-invalid="Boolean(errors.confirmPassword)"
        />
        <small class="field-error">{{ errors.confirmPassword }}</small>
      </label>
    </div>
    <button
      class="button primary full"
      type="submit"
      :disabled="submitting"
    >
      {{ submitting ? "正在创建…" : "创建管理员" }}
    </button>
  </form>
</template>
