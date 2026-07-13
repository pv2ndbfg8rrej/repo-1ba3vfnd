<script setup lang="ts">
import AppState from "../components/AppState.vue";

defineProps<{ title: string; description: string }>();
</script>

<template>
  <AppState mode="empty" :title="title" :description="description" />
</template>
