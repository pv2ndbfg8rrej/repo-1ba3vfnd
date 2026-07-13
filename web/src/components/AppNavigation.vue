<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from "vue";
import { RouterLink } from "vue-router";
import type { CurrentUser } from "../api";
import { navigationForUser } from "../navigation";

const props = defineProps<{
  user: CurrentUser;
  open: boolean;
}>();

const emit = defineEmits<{ close: [] }>();
const groups = computed(() => navigationForUser(props.user));

function onKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape" && props.open) {
    emit("close");
  }
}

onMounted(() => document.addEventListener("keydown", onKeydown));
onBeforeUnmount(() => document.removeEventListener("keydown", onKeydown));
</script>

<template>
  <div>
    <button
      v-if="open"
      class="drawer-scrim"
      type="button"
      aria-label="关闭导航"
      @click="$emit('close')"
    ></button>
    <aside id="primary-navigation" class="app-sidebar" :class="{ open }">
      <div class="brand">
        <span class="brand-mark" aria-hidden="true">R</span>
        <span>
          <strong>Rust Panel</strong>
          <small>SECURE AUTOMATION</small>
        </span>
        <button
          class="icon-button drawer-close"
          type="button"
          aria-label="关闭导航"
          @click="$emit('close')"
        >
          ×
        </button>
      </div>
      <nav aria-label="主导航">
        <section
          v-for="group in groups"
          :key="group.label"
          class="nav-group"
        >
          <h2>{{ group.label }}</h2>
          <template v-for="item in group.items" :key="item.label">
            <RouterLink
              v-if="item.to"
              class="nav-item"
              :to="item.to"
              @click="$emit('close')"
            >
              <span class="nav-icon" aria-hidden="true">{{ item.icon }}</span>
              <span>{{ item.label }}</span>
            </RouterLink>
            <span v-else class="nav-item planned" aria-disabled="true">
              <span class="nav-icon" aria-hidden="true">{{ item.icon }}</span>
              <span>{{ item.label }}</span>
              <small>规划中</small>
            </span>
          </template>
        </section>
      </nav>
      <div class="sidebar-footer">
        <span class="status-dot" aria-hidden="true"></span>
        <span>
          <strong>Portable Worker</strong>
          <small>默认非 root 模式</small>
        </span>
      </div>
    </aside>
  </div>
</template>
