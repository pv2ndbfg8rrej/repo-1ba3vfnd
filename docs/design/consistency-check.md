# 数据库、OpenAPI 与页面原型一致性检查

## 1. 检查结论

当前详细设计可进入实现评审：

- SQLite DDL 可执行，`PRAGMA integrity_check = ok`。
- OpenAPI 3.1 YAML 可解析，本地 `$ref` 全部可解析。
- Redocly 结构校验通过。
- 67 个 API Operation 的 Permission 均来自既定权限字典。
- 除登录和一次性 Setup Token 保护的首个管理员初始化外，所有写操作均声明
  Cookie Session + CSRF Header。
- 页面原型 HTML、CSS 和 JavaScript 可离线运行，浏览器控制台无错误。
- 页面中的 P0 核心动作均有对应 API 或明确为客户端行为。

## 2. 自动校验结果

### SQLite

```text
sqlite 3.37.2
PRAGMA integrity_check: ok
application tables: 27
SQLite internal tables: 1 (`sqlite_sequence`)
```

### OpenAPI

```text
OpenAPI: 3.1.0
paths: 48
operations: 67
schemas: 71
local refs missing: 0
unknown permissions: 0
mutating operations missing CSRF: 0
If-Match operations missing 412/428: 0
Redocly: valid
```

Redocly 配置只关闭文档风格规则：

- `operation-summary`
- `operation-4xx-response`
- `tag-description`
- `info-license`

结构、引用、Schema 和 Operation 校验保持启用。License 尚未决定，因此未虚构 License。

### 页面原型

```text
HTML parser: passed
JavaScript syntax check: passed
browser console errors: 0
interactive pages: 16
navigation entries: 14
```

已人工验证：

- Admin → Viewer → Operator 的权限视图切换。
- Viewer 隐藏写操作和管理导航。
- Operator 能从脚本列表进入 Run 日志。
- Run 日志模拟 SSE 追加、完成、取消和重试状态。
- Notification、Backup、System Settings 页面可导航。

## 3. 资源映射

| 领域 | SQLite | OpenAPI Schema | 页面 |
|---|---|---|---|
| 用户 | `users`, `sessions` | `User`, `Session` | 用户、个人 Session |
| RBAC | `roles`, `permissions`, `role_permissions`, `user_roles` | `Role`, `Permission` | 角色与权限矩阵 |
| 脚本 | `scripts`, `script_versions`, `tags`, `script_tags` | `Script`, `ScriptVersion` | 脚本列表、编辑器、版本 |
| 运行时 | `runtime_profiles` | `RuntimeProfile`/运行时字段 | 编辑器侧栏、Worker |
| 调度 | `schedules` | `Schedule`, `RetryPolicy` | 定时任务 |
| 执行 | `runs`, `run_attempts`, `run_logs` | `Run`, `RunDetail`, `RunAttempt`, `LogChunk` | Run 列表、详情、实时日志 |
| 环境变量 | `environment_variables` | `EnvironmentVariable` | 环境变量 |
| Git | `repositories`, `repository_credentials`, `repository_syncs` | `Repository`, Credential Requests, `RepositorySync` | Git 仓库 |
| 迁移 | `import_jobs` | `ImportJob`, `ImportPlan` | 青龙迁移 Stepper |
| 通知 | `notification_channels`, `notification_deliveries` | `NotificationChannel` | 通知 |
| Worker | `workers` | `Worker`, `SystemCapabilities` | Worker、系统设置 |
| 审计 | `audit_events` | `AuditEvent` | 审计日志 |
| 幂等 | `idempotency_records` | Header Contract | 不直接展示 |
| 备份 | `backup_jobs` | `BackupJob` | 备份 |
| 设置 | `app_settings` | `SystemSettings` | 系统设置 |

## 4. 页面动作到 API

| 页面动作 | API | Permission |
|---|---|---|
| 检查/完成首个管理员初始化 | `GET /setup/status`, `POST /setup/admin` | 一次性 Setup Token |
| 登录/退出 | `POST /auth/login`, `POST /auth/logout` | Session |
| 新建脚本 | `POST /scripts` | `scripts.write` |
| 查看/编辑脚本 | `GET/PATCH /scripts/{scriptId}` | `scripts.read/write` |
| 保存新版本 | `POST /scripts/{scriptId}/versions` | `scripts.write` |
| 激活历史版本 | `POST /scripts/{scriptId}/versions/{versionId}/activate` | `scripts.write` |
| 手动运行 | `POST /scripts/{scriptId}/run` | `runs.start` |
| 新建任务 | `POST /schedules` | `schedules.write` |
| 编辑/启停任务 | `PATCH /schedules/{scheduleId}`, `PUT .../enabled` | `schedules.write` |
| 查看 Run | `GET /runs/{runId}` | `runs.read` |
| 读取/流式日志 | `GET /runs/{runId}/logs`, `GET .../stream` | `runs.read` |
| 取消/重试 | `POST /runs/{runId}/cancel`, `POST .../retry` | `runs.cancel/start` |
| 新建/替换变量 | `POST /env-vars`, `PATCH /env-vars/{variableId}` | `secrets.write` |
| 创建/编辑仓库 | `POST /repositories`, `PATCH /repositories/{repositoryId}` | `sources.write` |
| 轮换 Git 凭据 | `PUT /repositories/{repositoryId}/credential` | `sources.write` |
| 同步仓库 | `POST /repositories/{repositoryId}/sync` | `sources.sync` |
| 青龙 Dry-run/Apply | `POST /imports/qinglong/dry-run`, `POST .../apply` | `imports.manage` |
| 用户管理 | `/users` | `users.manage` |
| 角色管理 | `/roles` | `roles.manage` |
| 审计查询 | `GET /audit-events` | `audit.read` |
| 创建/修改通知 | `/notification-channels` | `settings.manage` |
| 测试通知 | `POST /notification-channels/{channelId}/test` | `settings.manage` |
| Worker 能力 | `GET /workers`, `GET /system/capabilities` | Admin/Session |
| 系统设置 | `GET/PATCH /system/settings` | `settings.manage` |
| 创建/查询备份 | `GET/POST /backups` | `backups.manage` |
| 下载备份 | `GET /backups/{backupId}/download` | `backups.manage` |

客户端行为、不需要额外 API：

- 表格本地排序。
- 复制 Run ID。
- 日志自动滚动和换行。
- 将当前页数据导出为 CSV。
- Cron 人类可读预览；最终合法性仍由 API 校验。

## 5. 枚举一致性

### 脚本语言

```text
shell
python
javascript
typescript
```

数据库、OpenAPI 与页面展示一致。页面使用 `Shell/Python/JavaScript/TypeScript` 作为 Label。

### 网络模式

```text
none
internet
internal
```

- `internet` 在页面显示为 `Internet-only`。
- `internal` 必须填写 Allowlist，并经过 Capability 校验。
- 不支持所选模式时 UI 禁止保存，API 返回 `network_policy_unsupported`。

### Run 状态

```text
queued
claimed
running
succeeded
failed
timed_out
cancelled
skipped
```

状态 Badge、筛选器和 Run 详情均覆盖这些状态。

### 调度策略

```text
misfire: skip | run_once
concurrency: allow | forbid | replace
```

数据库 Check、API Enum 和 Schedule 表单一致。

### 通知

首版只支持：

```text
channel_kind: webhook
```

页面未提供 Email。事件筛选覆盖 Run 失败/超时/恢复、Worker 离线和备份失败。

## 6. 数据表示转换

| 数据库 | API/UI | 规则 |
|---|---|---|
| `*_at_ms INTEGER` | RFC 3339 `date-time` | Service 层统一 UTC 转换 |
| `0/1 INTEGER` | `boolean` | SQLx Mapper 转换 |
| `*_json TEXT` | JSON Object/Array | 入库前 Schema 校验 |
| `UUIDv7 TEXT` | `format: uuid` | API 不暴露生成细节 |
| `row_version` | ETag/`If-Match` | 修改成功后 +1 |
| `encrypted_*`, `nonce`, `key_version` | Masked/Configured 状态 | 明文永不读取返回 |
| `storage_key` | `download_available` + 下载端点 | 不泄露服务端路径 |

`app_settings` 的可清理数据保留策略使用单个 `setting_key = "retention"` JSON 文档，
因此 API 可以使用单个 `row_version` 做乐观锁。审计事件在 MVP 中永久保留，不属于
该可变设置。

## 7. 安全一致性

### 秘密

以下字段仅在请求 Schema 中出现，并标记 `writeOnly`：

- 环境变量 Value。
- HTTPS Token。
- SSH Private Key。
- Notification Webhook URL。
- Notification Signing Secret。
- 新密码。

响应只提供：

- `is_secret`。
- `config_masked`。
- `credential_kind`。
- `credential_configured`。

页面不提供“显示原值”，编辑时留空表示保持原值。

### CSRF

- 全局读取使用 `panel_session` Cookie。
- 除登录外，基于 Session 的 POST/PUT/PATCH/DELETE 都要求 `X-CSRF-Token`。
- `POST /setup/admin` 尚无 Session，改用部署时生成的一次性 `X-Setup-Token`；
  初始化完成后立即失效。
- API 校验脚本确认无遗漏。

### 幂等

`Idempotency-Key` 用于：

- 创建用户、脚本、脚本版本、Schedule、变量、仓库、通知。
- 手动运行、取消、重试。
- 仓库同步。
- QingLong Dry-run/Apply。
- 测试通知。
- 创建备份。

普通资源更新使用 `If-Match`，不依赖幂等记录。

### 乐观锁

`If-Match` 覆盖：

- 用户。
- 角色。
- 脚本。
- Schedule。
- 环境变量。
- 仓库和凭据轮换。
- 通知通道。
- 系统设置。

所有上述操作缺少 `If-Match` 时返回 428，提供的版本过期时统一返回 412。
409 仅保留给唯一约束、非法状态转换和其他业务冲突。

## 8. 调度与 Run 一致性

- Schedule 到期事务读取 `active_version_id` 并固定写入 `runs.script_version_id`。
- Run 同时冻结 `runtime_profile_id`、内部 Allowlist、Timeout、Retry Policy 和
  CPU/内存/PID/临时磁盘资源上限；之后的配置修改不影响已有 Run 或其 Retry。
- 页面 Run 详情链接到不可变 Script Version，而不是当前脚本内容。
- `(schedule_id, scheduled_for_ms)` Unique Index 是重复调度最终屏障。
- Run 和 Attempt 分离，页面显示 `Attempt 1 / 3`。
- Worker Lease、Heartbeat 和过期回收仅出现在 Run/Worker 页面，不允许用户手工篡改。
- 日志正文不进入 SQLite；`run_logs` 只保存对象位置、Offset、Hash 和截断标志。

## 9. 本轮发现并修正的问题

1. OpenAPI Update Schedule/Repository 最初复用了带必填字段的 Create Schema，已改为真正的 Partial Update Schema。
2. `allOf` 基础 Schema 的 `additionalProperties: false` 会阻止详情 Schema 扩展，已修正。
3. 页面最初缺少 Notification、Backup、System Settings，已补齐。
4. 页面曾展示 Email 通知，但数据库/API 首版只支持 Webhook，已删除 Email。
5. 页面 Notification 启停和设置保存最初没有 API，已补充 PATCH 接口。
6. 通知测试最初未声明 `Idempotency-Key`，已补充。
7. Git 凭据轮换最初未使用 `If-Match`，已补充。
8. Backup API 最初暴露内部 `storage_key`，已改为安全的下载状态和专用下载端点。
9. 首次部署缺少明确 Contract，已增加 Setup Status 和一次性 Token 保护的 Admin 初始化。
10. 乐观锁曾混用 409/412 且未声明缺失 Header，现统一为 stale=412、missing=428。
11. 脚本版本列表缺少创建动作，已增加 `POST /scripts/{scriptId}/versions`。
12. Run 响应未显式冻结内部 Allowlist、Retry、Timeout 和资源上限，现已补齐。
13. 审计保留期曾可配置，现明确 MVP 只追加并永久保留。

## 10. 实施前仍需产品确认

不阻塞技术实现，但建议在 UI 定稿前确认：

1. 正式产品名称和 Logo。
2. 开源协议。
3. 是否在 MVP 增加 Email 通知；当前设计仅 Webhook。
4. 审计导出是否需要服务端完整 CSV 导出；当前原型只导出已加载数据。
5. 常见 NAS 的首批官方验证清单。

## 11. 当前 Spike 的实施差距

本检查证明设计 Artifacts 彼此一致，不代表当前 Rust/Vue Spike 已实现目标 Contract：

- 当前公开 API 只有 System Health 和 Capabilities；Setup、Auth、Script Version 等目标
  Endpoint 尚未实现。
- 当前迁移通过 `runtime_snapshot_json` 保存部分运行时快照，但尚无本设计 Schema 中
  显式的 Allowlist、Timeout、Retry 和 Resource Limit Run 列。
- 用户 Session、RBAC、CSRF、秘密加密、真实脚本执行和任务级网络隔离仍未实现。
- 因本次范围禁止修改 Rust、现有 Migration 和 `web/src`，上述差距仅记录，不在本
  Baseline PR 中伪装为已支持。
