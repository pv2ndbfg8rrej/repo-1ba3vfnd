<script setup lang="ts">
import { onErrorCaptured, ref } from "vue";
import { RouterView } from "vue-router";
import AppState from "./components/AppState.vue";

const fatalError = ref("");

function reload(): void {
  window.location.reload();
}

onErrorCaptured((error) => {
  fatalError.value = error instanceof Error ? error.message : "页面渲染失败";
  return false;
});
</script>

<template>
  <a class="skip-link" href="#main-content">跳到主要内容</a>
  <AppState
    v-if="fatalError"
    mode="error"
    title="页面出现错误"
    :description="fatalError"
    action-label="重新加载"
    @action="reload"
  />
  <RouterView v-else />
</template>
