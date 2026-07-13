<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import {
  loadSystemStatus,
  type Health,
  type SystemCapabilities,
} from "../api";
import AppState from "../components/AppState.vue";

const health = ref<Health | null>(null);
const capabilities = ref<SystemCapabilities | null>(null);
const loading = ref(true);
const error = ref("");

const supportedNetworks = computed(
  () =>
    Object.values(capabilities.value?.network_modes ?? {}).filter(
      (mode) => mode.supported,
    ).length,
);
const availableRuntimes = computed(
  () =>
    capabilities.value?.runtimes.filter((runtime) => runtime.available).length ??
    0,
);

async function refresh(): Promise<void> {
  loading.value = true;
  error.value = "";
  try {
    const status = await loadSystemStatus();
    health.value = status.health;
    capabilities.value = status.capabilities;
  } catch (cause) {
    error.value =
      cause instanceof Error ? cause.message : "无法读取系统状态，请稍后重试";
  } finally {
    loading.value = false;
  }
}

onMounted(refresh);
</script>

<template>
  <div class="page">
    <header class="page-heading">
      <div>
        <span class="eyebrow">SYSTEM / OVERVIEW</span>
        <h1>系统状态概览</h1>
        <p>Rust 控制平面、SQLite 调度事务和 Worker 能力摘要。</p>
      </div>
      <button
        class="button"
        type="button"
        :disabled="loading"
        @click="refresh"
      >
        <span :class="{ spinning: loading }" aria-hidden="true">↻</span>
        {{ loading ? "检查中" : "刷新状态" }}
      </button>
    </header>

    <AppState
      v-if="error && !health"
      mode="error"
      title="API 暂不可用"
      :description="error"
      action-label="重试"
      @action="refresh"
    />
    <template v-else>
      <section class="overview-hero">
        <div>
          <span class="status-pill" :class="{ offline: error }">
            <span aria-hidden="true"></span>
            {{
              error ? "连接异常" : loading ? "正在探测" : "控制平面在线"
            }}
          </span>
          <h2>可信脚本的<br /><em>安全调度基线</em></h2>
          <p>
            无法强制执行的网络能力保持关闭，运行时镜像仅在固定可信摘要后启用。
          </p>
        </div>
        <div class="hero-mark" aria-hidden="true">RS</div>
      </section>

      <section class="metrics" aria-label="系统摘要">
        <article>
          <span>API 版本</span>
          <strong>{{ health?.version ?? "—" }}</strong>
          <small>Axum / Tokio</small>
        </article>
        <article>
          <span>数据库</span>
          <strong>{{ health?.database === "ok" ? "SQLite" : "—" }}</strong>
          <small>WAL + STRICT</small>
        </article>
        <article>
          <span>可用运行时</span>
          <strong>
            {{ availableRuntimes }}/{{ capabilities?.runtimes.length ?? 4 }}
          </strong>
          <small>镜像固定后启用</small>
        </article>
        <article>
          <span>网络模式</span>
          <strong>{{ supportedNetworks }}/3</strong>
          <small>能力不足时 fail-closed</small>
        </article>
      </section>

      <section class="overview-grid">
        <article class="panel">
          <div class="panel-heading">
            <div>
              <span class="eyebrow">RUNTIME MATRIX</span>
              <h3>运行时能力</h3>
            </div>
            <span class="code-chip">
              {{ capabilities?.architecture ?? "detecting" }}
            </span>
          </div>
          <div class="status-list">
            <div
              v-for="runtime in capabilities?.runtimes ?? []"
              :key="runtime.language"
              class="status-row"
            >
              <span class="runtime-icon">
                {{ runtime.language.slice(0, 2).toUpperCase() }}
              </span>
              <div>
                <strong>{{ runtime.language }}</strong>
                <small>固定镜像摘要</small>
              </div>
              <span
                class="state-badge"
                :class="{ ready: runtime.available }"
              >
                {{ runtime.available ? "可用" : "待配置" }}
              </span>
            </div>
            <div v-if="loading" class="skeleton-list">
              <span v-for="index in 4" :key="index"></span>
            </div>
          </div>
        </article>
        <article class="panel">
          <div class="panel-heading">
            <div>
              <span class="eyebrow">FAIL-CLOSED POLICY</span>
              <h3>网络隔离能力</h3>
            </div>
            <span class="code-chip">
              {{ capabilities?.deployment_profile ?? "portable" }}
            </span>
          </div>
          <div class="status-list">
            <div
              v-for="(mode, name) in capabilities?.network_modes ?? {}"
              :key="name"
              class="status-row"
            >
              <span
                class="network-line"
                :class="{ enabled: mode.supported }"
              ></span>
              <div>
                <strong>{{ name }}</strong>
                <small>{{ mode.reason ?? mode.enforcement }}</small>
              </div>
              <span
                class="state-badge"
                :class="{ ready: mode.supported }"
              >
                {{ mode.supported ? "支持" : "关闭" }}
              </span>
            </div>
          </div>
        </article>
      </section>
    </template>
  </div>
</template>
