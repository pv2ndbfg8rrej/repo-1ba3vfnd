<script setup lang="ts">
withDefaults(
  defineProps<{
    mode: "loading" | "error" | "forbidden" | "not-found" | "empty";
    title: string;
    description: string;
    actionLabel?: string;
  }>(),
  { actionLabel: "" },
);

defineEmits<{ action: [] }>();
</script>

<template>
  <section
    class="state-panel"
    :class="`state-${mode}`"
    :aria-busy="mode === 'loading'"
    :role="mode === 'error' ? 'alert' : 'status'"
  >
    <span class="state-symbol" aria-hidden="true">
      {{
        mode === "loading"
          ? "…"
          : mode === "error"
            ? "!"
            : mode === "forbidden"
              ? "403"
              : mode === "not-found"
                ? "404"
                : "○"
      }}
    </span>
    <h1>{{ title }}</h1>
    <p>{{ description }}</p>
    <button
      v-if="actionLabel"
      class="button primary"
      type="button"
      @click="$emit('action')"
    >
      {{ actionLabel }}
    </button>
  </section>
</template>
