<script setup lang="ts">
import { reactive, ref } from "vue";
import { ApiError, api } from "../api";
import { authStore } from "../auth";

const user = authStore.state.user;
const form = reactive({
  displayName: user?.display_name ?? "",
  email: user?.email ?? "",
});
const saving = ref(false);
const message = ref("");
const error = ref("");

async function save(): Promise<void> {
  if (!authStore.state.user || !form.displayName.trim()) {
    error.value = "显示名称不能为空";
    return;
  }
  saving.value = true;
  error.value = "";
  message.value = "";
  try {
    const updated = await api.updateCurrentUser(
      {
        display_name: form.displayName.trim(),
        email: form.email.trim() || null,
      },
      authStore.state.user.row_version,
    );
    authStore.replaceUser(updated);
    message.value = "个人资料已更新";
  } catch (cause) {
    error.value =
      cause instanceof ApiError &&
      (cause.status === 409 || cause.status === 412)
        ? "资料已被其他会话更新，请刷新后重试"
        : cause instanceof Error
          ? cause.message
          : "保存失败";
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <div class="page narrow">
    <header class="page-heading">
      <div>
        <span class="eyebrow">ACCOUNT</span>
        <h1>个人资料</h1>
        <p>管理当前账户的显示信息。</p>
      </div>
    </header>
    <form class="panel form-panel" novalidate @submit.prevent="save">
      <div v-if="message" class="notice success" role="status">
        {{ message }}
      </div>
      <div v-if="error" class="notice danger" role="alert">{{ error }}</div>
      <label class="field">
        <span>用户名</span>
        <input :value="user?.username" disabled />
      </label>
      <label class="field">
        <span>显示名称</span>
        <input
          v-model="form.displayName"
          autocomplete="name"
          maxlength="100"
          required
        />
      </label>
      <label class="field">
        <span>邮箱</span>
        <input v-model="form.email" type="email" autocomplete="email" />
      </label>
      <div class="form-actions">
        <button class="button primary" type="submit" :disabled="saving">
          {{ saving ? "保存中…" : "保存资料" }}
        </button>
      </div>
    </form>
  </div>
</template>
