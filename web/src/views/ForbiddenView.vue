<script setup lang="ts">
import { useRouter } from "vue-router";
import AppState from "../components/AppState.vue";

const router = useRouter();
</script>

<template>
  <AppState
    mode="forbidden"
    title="无权访问"
    description="当前角色缺少访问此页面所需的权限。"
    action-label="返回概览"
    @action="router.push('/overview')"
  />
</template>
