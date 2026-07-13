<script setup lang="ts">
import { useRouter } from "vue-router";
import AppState from "../components/AppState.vue";

const router = useRouter();
</script>

<template>
  <main id="main-content" tabindex="-1">
    <AppState
      mode="error"
      title="服务暂不可用"
      description="无法读取应用初始化状态，请确认 API 正常运行后重试。"
      action-label="重试"
      @action="router.go(0)"
    />
  </main>
</template>
