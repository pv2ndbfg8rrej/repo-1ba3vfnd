<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api, type Session } from "../api";
import AppState from "../components/AppState.vue";

const sessions = ref<Session[]>([]);
const loading = ref(true);
const error = ref("");
const revoking = ref("");

function formatDate(value: string): string {
  return new Intl.DateTimeFormat("zh-CN", {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(value));
}

async function load(): Promise<void> {
  loading.value = true;
  error.value = "";
  try {
    sessions.value = (await api.getSessions()).items;
  } catch (cause) {
    error.value =
      cause instanceof Error ? cause.message : "无法读取登录会话";
  } finally {
    loading.value = false;
  }
}

async function revoke(session: Session): Promise<void> {
  if (
    session.current ||
    !window.confirm("撤销此登录会话？该设备需要重新登录。")
  ) {
    return;
  }
  revoking.value = session.id;
  try {
    await api.revokeSession(session.id);
    sessions.value = sessions.value.filter((item) => item.id !== session.id);
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : "撤销失败";
  } finally {
    revoking.value = "";
  }
}

onMounted(load);
</script>

<template>
  <div class="page">
    <header class="page-heading">
      <div>
        <span class="eyebrow">ACCOUNT / SECURITY</span>
        <h1>登录会话</h1>
        <p>检查并撤销其他设备上的 Session。</p>
      </div>
      <button class="button" type="button" :disabled="loading" @click="load">
        刷新
      </button>
    </header>
    <AppState
      v-if="loading"
      mode="loading"
      title="正在读取会话"
      description="请稍候。"
    />
    <AppState
      v-else-if="error && sessions.length === 0"
      mode="error"
      title="无法读取会话"
      :description="error"
      action-label="重试"
      @action="load"
    />
    <AppState
      v-else-if="sessions.length === 0"
      mode="empty"
      title="没有活动会话"
      description="当前账户没有可显示的会话。"
    />
    <div v-else class="panel table-wrap">
      <table>
        <thead>
          <tr>
            <th>设备</th>
            <th>来源 IP</th>
            <th>最近活动</th>
            <th>过期时间</th>
            <th><span class="visually-hidden">操作</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="session in sessions" :key="session.id">
            <td>
              <strong>{{ session.user_agent || "未知设备" }}</strong>
              <span v-if="session.current" class="state-badge ready">
                当前会话
              </span>
            </td>
            <td>{{ session.source_ip || "未知" }}</td>
            <td>{{ formatDate(session.last_seen_at) }}</td>
            <td>{{ formatDate(session.expires_at) }}</td>
            <td>
              <button
                class="button danger small"
                type="button"
                :disabled="session.current || revoking === session.id"
                @click="revoke(session)"
              >
                {{ revoking === session.id ? "撤销中…" : "撤销" }}
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>
