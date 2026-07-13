<script setup lang="ts">
import { RouterView } from "vue-router";
</script>

<template>
  <main id="main-content" class="setup-layout" tabindex="-1">
    <div class="setup-intro">
      <span class="eyebrow">FIRST-RUN SETUP</span>
      <h1>建立首个管理员账户</h1>
      <p>Setup Token 仅用于首次初始化。完成后系统将关闭此入口。</p>
      <ol>
        <li>验证部署时生成的 Setup Token</li>
        <li>创建首个 Admin</li>
        <li>使用 HttpOnly Session 登录</li>
      </ol>
    </div>
    <section class="auth-card setup-card">
      <RouterView />
    </section>
  </main>
</template>
