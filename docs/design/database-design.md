# 数据库详细设计

## 1. 设计目标

- MVP 使用 SQLite，单机部署无外部数据库依赖。
- 通过明确事务、唯一约束和状态机保证调度不重复、运行可恢复。
- 所有时间存储为 UTC Unix 毫秒，API 使用 RFC 3339。
- 主键使用应用生成的 UUIDv7 字符串，便于按时间局部有序并迁移到 PostgreSQL。
- 敏感数据使用应用层 AEAD 加密，数据库仅保存密文、nonce 和密钥版本。
- 表结构避免依赖 SQLite 隐式类型，全部使用 `STRICT`。
- 领域层不同时维护 SQLite/PostgreSQL 两套 SQL；P1 迁移时实现 PostgreSQL Adapter。

完整可执行 DDL：`schema.sql`。

## 2. SQLite 运行参数

每个连接必须执行：

```sql
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
```

连接池建议：

- API 读写连接：4–8。
- Scheduler 保留 1 个连接。
- 备份使用 SQLite Online Backup API。
- 不把活跃数据库放到 SMB/NFS。
- 发生 `SQLITE_BUSY` 时只对幂等事务做带抖动短重试。

## 3. 类型约定

| 逻辑类型 | SQLite | API |
|---|---|---|
| ID | `TEXT` UUIDv7 | `string`, `format: uuid` |
| 时间 | `INTEGER` Unix 毫秒 | RFC 3339 `date-time` |
| Boolean | `INTEGER` + `CHECK IN (0,1)` | `boolean` |
| Enum | `TEXT` + `CHECK` | OpenAPI enum |
| JSON | `TEXT` + `json_valid` | typed object/array |
| 密文 | `BLOB` | 永不直接返回 |
| 内容摘要 | 小写十六进制 SHA-256 | string |

所有用户输入的可比较名称同时保存 `*_normalized`：

- Unicode NFKC。
- 去除首尾空白。
- 用户名和邮箱转小写。
- 脚本、角色、仓库名称是否大小写敏感由产品统一；MVP 建议不敏感。

## 4. 实体关系

```mermaid
erDiagram
    users ||--o{ sessions : owns
    users }o--o{ roles : user_roles
    roles }o--o{ permissions : role_permissions

    repositories ||--o| repository_credentials : authenticates_with
    repositories ||--o{ repository_syncs : has
    repositories ||--o{ scripts : sources

    runtime_profiles ||--o{ scripts : executes
    scripts ||--o{ script_versions : versions
    scripts ||--o{ schedules : schedules
    scripts }o--o{ tags : script_tags

    scripts ||--o{ environment_variables : scope
    schedules ||--o{ environment_variables : scope

    schedules ||--o{ runs : triggers
    script_versions ||--o{ runs : freezes
    runtime_profiles ||--o{ runs : freezes
    runs ||--o{ run_attempts : retries
    workers ||--o{ run_attempts : executes
    run_attempts ||--|| run_logs : produces

    notification_channels ||--o{ notification_deliveries : sends
    runs ||--o{ notification_deliveries : causes
    users ||--o{ audit_events : acts
```

## 5. 身份与权限

### 首个管理员初始化

`POST /setup/admin` 在 `BEGIN IMMEDIATE` 事务内检查 `users` 为空，创建首个 Admin、
写审计事件并使一次性 Setup Token 失效。并发初始化只有一个事务可成功；后续请求
返回 409。Setup Token 不写入业务表明文，且初始化完成后端点保持不可用。

### `users`

关键规则：

- `username_normalized` 全局唯一。
- 删除采用 `deleted_at_ms` 软删除。
- `status=disabled` 后撤销全部 Session。
- 登录失败使用 `failed_login_count` 和 `locked_until_ms`。
- 更新使用 `row_version` 乐观锁：

```sql
UPDATE users
SET display_name = ?, updated_at_ms = ?, row_version = row_version + 1
WHERE id = ? AND row_version = ?;
```

请求缺少 `If-Match` 时返回 `428 precondition_required`；提供的版本已过期时返回
`412 precondition_failed`。`409` 只用于唯一约束、非法状态转换等业务冲突。

### `sessions`

- 浏览器只持有随机 Session Token。
- 数据库只保存 `SHA-256(token)`，泄库后不能直接复用。
- 同时设置空闲过期和绝对过期。
- 角色或密码变化时撤销相关 Session，避免旧权限继续生效。

### `roles` / `permissions`

预置权限：

```text
users.manage
roles.manage
scripts.read
scripts.write
schedules.read
schedules.write
runs.read
runs.start
runs.cancel
env.read
env.write
secrets.write
sources.read
sources.write
sources.sync
audit.read
settings.manage
backups.manage
imports.manage
```

角色与权限采用多对多。禁止以下操作：

- 停用最后一个有效 Admin。
- 删除最后一个包含完整管理员权限的角色。
- 当前用户移除自己的最后一个 Admin 角色，除非另有有效 Admin。

这些约束需要在同一 `BEGIN IMMEDIATE` 事务内检查和更新。

## 6. 脚本、版本与仓库

### `scripts`

- 保存脚本身份、语言、来源和当前激活版本。
- 运行时不读取“最新文件”，必须绑定 `script_versions.id`。
- Git 脚本通过 `(repository_id, repository_path)` 唯一。
- 本地脚本通过名称唯一；删除后允许重用名称。

创建本地脚本事务：

1. 插入 `scripts(active_version_id=NULL)`。
2. 插入首个 `script_versions`。
3. 更新 `scripts.active_version_id`。
4. 写审计事件。
5. 提交。

### `script_versions`

- 内容不可变。
- `(script_id, version_number)` 唯一。
- 同脚本相同 SHA-256 不重复创建版本。
- Run 保存版本 ID，所以脚本回滚不会改变历史运行。

### `repositories`

- `remote_url` 永不包含 Token。
- Credential 与 Repository 分表，列表接口不 JOIN 密文。
- SSH 指纹与 Deploy Key 一起保存，防止静默接受新主机。
- 同步结果进入 `repository_syncs`，便于 UI 展示历史与失败原因。

同步事务边界：

1. 网络 clone/fetch 在事务外完成。
2. 验证路径、扩展名、符号链接和 commit。
3. 开启 `BEGIN IMMEDIATE`。
4. upsert Script，按内容哈希创建 Version。
5. 更新 Repository 的 commit 和同步时间。
6. 写同步结果及审计事件。
7. 提交。

网络操作绝不能占用数据库写锁。

## 7. 调度与运行

### `schedules`

`next_run_at_ms` 是 Scheduler 的查询入口：

```sql
SELECT id
FROM schedules
WHERE enabled = 1
  AND deleted_at_ms IS NULL
  AND next_run_at_ms <= ?
ORDER BY next_run_at_ms, id
LIMIT ?;
```

索引 `schedules_due_idx` 覆盖该查询。

### 生成计划运行

对每个到期 Schedule 执行短事务：

```text
BEGIN IMMEDIATE
  重新读取 Schedule，并验证仍启用且仍到期
  读取 Script.active_version_id 和 Runtime Profile
  INSERT Run(schedule_id, scheduled_for_ms, ...)
  计算下一次 next_run_at_ms
  UPDATE Schedule
  INSERT Audit Event
COMMIT
```

`runs_schedule_occurrence_uq(schedule_id, scheduled_for_ms)` 是最终防重复屏障。
重复插入视为另一个 Scheduler 已处理，不作为系统错误。

### `runs`

Run 表示一次逻辑执行；Retry 不覆盖原结果。

```text
queued -> claimed -> running -> succeeded
                            -> failed
                            -> timed_out
                            -> cancelled
queued -> skipped
```

Run 冻结：

- `script_version_id`
- `runtime_profile_id`
- `runtime_snapshot_json`
- `env_snapshot_sha256`
- `command_args_json`
- `network_mode`
- `internal_allowlist_json`
- `timeout_seconds`
- `retry_policy_json`
- `resource_limits_json`（CPU、内存、PID 和临时磁盘上限）

这些字段在 Run 入队事务中一次写入。之后修改 Script、Schedule 或 Runtime Profile
不得改变已有 Run；Retry 读取父 Run 的冻结值，而不是重新读取当前配置。

不把环境变量明文快照写入 Run。Worker 在领取时解析变量层级：

```text
global < script < schedule
```

后者覆盖前者，最终只保存摘要用于审计。

### `run_attempts`

每次领取或重试创建 Attempt：

- `attempt_number` 从 1 递增。
- Claim 生成随机 Lease Token，数据库只存哈希。
- Worker 心跳延长 `lease_expires_at_ms`。
- Lease 到期后 Reaper 标记 `lease_expired`，根据重试策略创建新 Attempt。

领取事务：

```text
BEGIN IMMEDIATE
  SELECT 一个 queued Run
  检查并发策略和 Worker 能力
  INSERT Attempt(status=claimed, lease...)
  UPDATE Run status=claimed
  UPDATE Worker active_run_count
COMMIT
```

SQLite 单写者模型下无需 `SKIP LOCKED`；事务必须短，不能在锁内启动进程。

### 并发策略

- `allow`：使用 Run ID 作为 `concurrency_key`。
- `forbid`：同 Schedule 有 `claimed/running` Run 时新 Run 标记 `skipped`。
- `replace`：事务内标记旧 Run `cancel_requested_at_ms`，新 Run 仍排队；Worker 完成取消后再启动。

### 取消

取消请求只写 `cancel_requested_at_ms`，Worker 异步执行终止：

1. 终止完整进程组或容器。
2. 更新 Attempt。
3. 更新 Run 为 `cancelled`。
4. 减少 Worker active count。
5. 写审计和通知事件。

## 8. 环境变量与秘密

`environment_variables` 使用显式 Scope：

- `global`：无外键。
- `script`：只设置 `script_id`。
- `schedule`：只设置 `schedule_id`。

数据库 Check 保证三者互斥。名称唯一索引按 Scope 分开。

所有值统一加密，避免以后将普通变量改为秘密时迁移明文。建议密文信封：

```text
key_version
nonce
ciphertext = AEAD(master-derived-key, plaintext, AAD)
AAD = table + row_id + variable_name_normalized + scope
```

读取规则：

- `env.read`：返回名称、Scope、状态和遮罩。
- `secrets.write`：允许替换值。
- 不提供“显示原值”接口。

## 9. 日志

日志正文不写 SQLite，避免高频写锁：

```text
data/logs/{run_id}/{attempt_number}.log
```

`run_logs` 只保存：

- 存储位置。
- 下一个事件序号。
- 字节数和行数。
- 是否截断。
- 最终 SHA-256。

日志写入器在内存累计小块后顺序追加文件，并每 1 秒或每 64 KiB 更新一次元数据。
SSE 使用事件序号恢复；序号到文件偏移的稀疏索引可以作为 P1 优化。

## 10. 审计

`audit_events` 只追加，事件哈希形成链：

```text
event_hash = SHA256(previous_event_hash || canonical_event_json)
```

敏感值、Token、Cookie、脚本环境明文不得进入 `metadata_json`。

MVP 不清理或删除审计事件，也不提供可调整的审计保留期。备份必须包含完整审计链；
容量控制只适用于日志、Run 元数据、同步历史等可清理数据。未来若引入归档或删除，
必须先定义可验证的签名归档和链连续性迁移流程。

SQLite 无独立数据库用户，无法靠 DB 权限真正防止应用进程篡改，因此哈希链只提供
篡改迹象，不等同于不可篡改存储。高要求环境可定期把链头发送到外部日志系统。

建议动作命名：

```text
auth.login
user.create
user.disable
role.permissions.update
script.create
script.version.create
schedule.update
run.start
run.cancel
env.replace
repository.sync
import.apply
backup.create
```

## 11. 青龙导入

`import_jobs` 分两阶段：

1. `dry-run`：解析输入、校验 Cron、计算对象映射和告警。
2. `apply`：校验 source fingerprint 未变化，在事务中应用。

Apply 顺序：

```text
Repositories -> Credentials placeholder -> Scripts -> Versions
-> Environment Variables -> Schedules -> Audit
```

任何错误回滚整个事务。导入的 Schedule 在事务内先创建为 disabled，
所有对象成功后再统一恢复源启用状态。

## 12. 保留与清理

默认策略：

| 数据 | 默认保留 |
|---|---|
| Session | 过期后 30 天 |
| Run 元数据 | 180 天 |
| Run 日志 | 30 天 |
| Repository Sync | 90 天 |
| Notification Delivery | 90 天 |
| Audit Event | MVP 永久保留，不参与清理 |
| Import Report | 90 天 |
| Idempotency Record | 24 小时 |

清理任务按小批次执行，每批最多 500 行/文件，避免长写锁。

## 13. 备份与迁移

备份清单：

- SQLite 一致性快照。
- Script/Log 文件。
- 运行时与应用版本。
- Schema migration 版本。
- 文件 SHA-256。

主密钥不进入普通备份包；恢复文档必须要求单独提供同版本主密钥。

迁移规则：

- 仅前向 Migration 自动执行。
- 启动前自动备份。
- Migration 失败时服务保持不可写，不能带半迁移 Schema 继续运行。
- 每个 Migration 在空库、上一发布版本数据库副本上验证。

## 14. PostgreSQL 演进

P1 多节点迁移时：

- UUIDv7 改为原生 `uuid`。
- Unix 毫秒改为 `timestamptz` 或保留 bigint 并在边界转换。
- JSON Text 改为 `jsonb`。
- Worker 领取使用 `FOR UPDATE SKIP LOCKED`。
- Scheduler 用唯一约束维持 exactly-once enqueue。
- 审计和日志可分区。

领域 ID、状态机、唯一约束和 API 不因数据库变化而改变。
