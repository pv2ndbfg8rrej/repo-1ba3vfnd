<script setup lang="ts">
import { RouterView } from "vue-router";
</script>

<template>
  <main id="main-content" class="public-layout" tabindex="-1">
    <section class="public-brand" aria-label="Rust Script Panel">
      <span class="brand-mark large" aria-hidden="true">R</span>
      <p class="eyebrow">SECURE AUTOMATION FOUNDATION</p>
      <h1>Rust Script Panel</h1>
      <p>可信脚本的安全调度控制平面。</p>
    </section>
    <section class="auth-card">
      <RouterView />
    </section>
  </main>
</template>
