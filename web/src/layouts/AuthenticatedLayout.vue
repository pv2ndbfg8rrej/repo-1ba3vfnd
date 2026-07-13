<script setup lang="ts">
import { computed, ref } from "vue";
import { RouterLink, RouterView, useRoute, useRouter } from "vue-router";
import { authStore } from "../auth";
import AppNavigation from "../components/AppNavigation.vue";

const drawerOpen = ref(false);
const route = useRoute();
const router = useRouter();
const user = computed(() => authStore.state.user);

async function logout(): Promise<void> {
  await authStore.logout();
  await router.push("/login");
}
</script>

<template>
  <div v-if="user" class="app-shell">
    <AppNavigation
      :user="user"
      :open="drawerOpen"
      @close="drawerOpen = false"
    />
    <div class="app-main">
      <header class="topbar">
        <button
          class="icon-button menu-button"
          type="button"
          aria-label="打开导航"
          aria-controls="primary-navigation"
          :aria-expanded="drawerOpen"
          @click="drawerOpen = true"
        >
          ☰
        </button>
        <div class="breadcrumbs">
          <span>Rust Panel</span>
          <strong>{{ route.meta.title }}</strong>
        </div>
        <span class="system-pill">
          <span aria-hidden="true"></span>
          控制平面
        </span>
        <RouterLink class="user-chip" to="/profile">
          <span class="avatar" aria-hidden="true">
            {{ user.display_name.slice(0, 1).toUpperCase() }}
          </span>
          <span>
            <strong>{{ user.display_name }}</strong>
            <small>{{ user.roles.join(" · ") }}</small>
          </span>
        </RouterLink>
        <button
          class="button ghost logout-button"
          type="button"
          @click="logout"
        >
          退出
        </button>
      </header>
      <main id="main-content" class="page-content" tabindex="-1">
        <RouterView />
      </main>
    </div>
  </div>
</template>
