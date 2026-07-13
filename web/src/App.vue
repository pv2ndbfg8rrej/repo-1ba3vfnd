<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import {
  loadSystemStatus,
  type Health,
  type SystemCapabilities,
} from "./api";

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
  <div class="shell">
    <aside class="sidebar">
      <div class="brand">
        <span class="brand-mark">R</span>
        <span>
          <strong>Rust Panel</strong>
          <small>TECHNICAL SPIKE</small>
        </span>
      </div>
      <nav aria-label="主导航">
        <a class="nav-item active" href="#overview">
          <span class="nav-icon">⌁</span> 系统概览
        </a>
        <span class="nav-label">自动化</span>
        <a class="nav-item disabled" href="#scripts">
          <span class="nav-icon">⌘</span> 脚本
          <span class="coming-soon">后续</span>
        </a>
        <a class="nav-item disabled" href="#schedules">
          <span class="nav-icon">◷</span> 定时任务
          <span class="coming-soon">后续</span>
        </a>
        <a class="nav-item disabled" href="#runs">
          <span class="nav-icon">▷</span> 运行记录
          <span class="coming-soon">后续</span>
        </a>
      </nav>
      <div class="sidebar-footer">
        <span class="pulse-dot"></span>
        <div>
          <strong>Portable Worker</strong>
          <small>默认非 root 模式</small>
        </div>
      </div>
    </aside>

    <main>
      <header class="topbar">
        <div>
          <span class="eyebrow">SYSTEM / OVERVIEW</span>
          <h1>项目骨架状态</h1>
        </div>
        <button :disabled="loading" type="button" @click="refresh">
          <span :class="{ spinning: loading }">↻</span>
          {{ loading ? "检查中" : "刷新状态" }}
        </button>
      </header>

      <section v-if="error" class="alert" role="alert">
        <div>
          <strong>API 暂不可用</strong>
          <p>{{ error }}</p>
        </div>
        <button type="button" @click="refresh">重试</button>
      </section>

      <section id="overview" class="hero">
        <div>
          <span class="status-pill" :class="{ offline: error }">
            <span></span>
            {{ error ? "连接异常" : loading ? "正在探测" : "控制平面在线" }}
          </span>
          <h2>可信脚本的<br /><em>安全调度基线</em></h2>
          <p>
            Rust 控制平面、SQLite 事务调度和独立 Worker
            已组成首个可演进骨架。无法强制执行的网络能力将保持关闭。
          </p>
        </div>
        <div class="hero-orbit" aria-hidden="true">
          <div class="orbit outer"><span></span></div>
          <div class="orbit inner"><span></span></div>
          <div class="core">RS</div>
        </div>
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
          <strong
            >{{ availableRuntimes }}/{{
              capabilities?.runtimes.length ?? 4
            }}</strong
          >
          <small>镜像固定后启用</small>
        </article>
        <article>
          <span>网络模式</span>
          <strong>{{ supportedNetworks }}/3</strong>
          <small>能力不足时 fail-closed</small>
        </article>
      </section>

      <section class="grid">
        <article class="panel">
          <div class="panel-heading">
            <div>
              <span class="eyebrow">RUNTIME MATRIX</span>
              <h3>运行时能力</h3>
            </div>
            <span class="architecture">{{
              capabilities?.architecture ?? "detecting"
            }}</span>
          </div>
          <div class="runtime-list">
            <div
              v-for="runtime in capabilities?.runtimes ?? []"
              :key="runtime.language"
              class="runtime-row"
            >
              <span class="runtime-icon">{{
                runtime.language.slice(0, 2).toUpperCase()
              }}</span>
              <div>
                <strong>{{ runtime.language }}</strong>
                <small>固定镜像摘要</small>
              </div>
              <span class="state" :class="{ ready: runtime.available }">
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
            <span class="profile">{{
              capabilities?.deployment_profile ?? "portable"
            }}</span>
          </div>
          <div class="network-list">
            <div
              v-for="(mode, name) in capabilities?.network_modes ?? {}"
              :key="name"
              class="network-row"
            >
              <span class="network-line" :class="{ enabled: mode.supported }"></span>
              <div>
                <strong>{{ name }}</strong>
                <small>{{ mode.reason ?? mode.enforcement }}</small>
              </div>
              <span class="state" :class="{ ready: mode.supported }">
                {{ mode.supported ? "支持" : "关闭" }}
              </span>
            </div>
          </div>
        </article>
      </section>

      <footer>
        <span>Rust Script Panel · Technical Spike</span>
        <span>调度幂等 · Lease 恢复 · 非 root Worker</span>
      </footer>
    </main>
  </div>
</template>
