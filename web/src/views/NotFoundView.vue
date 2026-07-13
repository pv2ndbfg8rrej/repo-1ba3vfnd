<script setup lang="ts">
import { useRouter } from "vue-router";
import AppState from "../components/AppState.vue";

const router = useRouter();
</script>

<template>
  <AppState
    mode="not-found"
    title="页面不存在"
    description="此地址可能已移动，或从未存在。"
    action-label="返回概览"
    @action="router.push('/overview')"
  />
</template>
