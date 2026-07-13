# Rust Script Panel

青龙面板风格的团队脚本管理应用。当前仓库是项目骨架与技术 Spike，验证 Rust
控制平面、SQLite 调度事务、Worker Lease 和 Vue 管理端的关键技术路径。

## 当前能力

- Rust 2024 Workspace：
  - `panel-api`：Axum API 与管理端静态文件服务。
  - `panel-core`：跨进程领域契约。
  - `panel-db`：SQLx SQLite 与事务实现。
  - `panel-worker`：独立非 root Worker 骨架。
- 完整首版 SQLite DDL 和 RBAC/Runtime Profile 系统种子数据。
- 单次首个 Admin 引导、Argon2id 登录、哈希 Session、双 Cookie CSRF 与 RBAC
  权限提取/校验基础。
- AES-256-GCM 密钥版本化秘密工具和原子哈希链审计写入/验证器。
- Schedule Occurrence 唯一屏障和 `BEGIN IMMEDIATE` 调度事务。
- Run 原子领取、Attempt Lease、容量计数、完成和过期 Lease 恢复。
- Vue 3 + TypeScript 系统状态页。
- 非 root、只读文件系统、无宿主 Docker Socket 的 Docker Compose 基线。

## 安全边界

本 Spike **不执行实际脚本**。Worker 领取任务后只模拟执行并完成 Attempt。

全部任务网络能力当前采用 fail-closed：

- `none`：尚未实现每次运行的网络 Namespace。
- `internet`：尚不能保证阻断宿主机和 LAN。
- `internal`：尚未实现任务级 Allowlist。

Compose Control Network 无外部路由，只是 Worker 控制通道的纵深防御，不等同于
任务级网络隔离，因此能力 API 会把三种模式都报告为不支持。

系统 Runtime Profile 默认未激活，部署者必须固定可信镜像摘要后才能启用。内部
Worker API 继续由 `X-Panel-Internal-Token` 保护。

## 环境要求

- Rust stable，最低 1.85
- Node.js 20
- npm 10
- Docker 27 与 Docker Compose 2（容器方式）

## 本地开发

```bash
cp .env.example .env
mkdir -p secrets
openssl rand -base64 32 > secrets/setup-token
KEY="$(openssl rand -base64 32)" \
  && printf '{"active_version":1,"keys":{"1":"%s"}}\n' "$KEY" \
  > secrets/master-keys.json
make bootstrap
```

终端 1：

```bash
make dev-api
```

终端 2：

```bash
make dev-web
```

访问 Vite 输出的管理端地址。开发服务器会把 `/api` 代理到
`http://127.0.0.1:8080`。

单次运行 Worker 骨架：

```bash
PANEL_API_URL=http://127.0.0.1:8080 \
PANEL_INTERNAL_TOKEN=development-only-change-me \
PANEL_WORKER_ID=018f3000-0000-7000-8000-000000000001 \
PANEL_WORKER_ONCE=true \
cargo run -p panel-worker
```

## Docker Compose

先设置非默认内部令牌：

```bash
cp .env.example .env
# 编辑 .env 中的 PANEL_INTERNAL_TOKEN，并按“本地开发”生成两个秘密文件。
# TLS 终止部署保持 PANEL_COOKIE_SECURE=true。
docker compose up --build
```

管理端和 API 通过 `http://127.0.0.1:8080` 暴露。Worker 只连接内部 Control
Network；未挂载 Docker Socket。

Compose 默认只发布到 `127.0.0.1`。`PANEL_BIND_ADDRESS` 可覆盖该地址，但当前 Spike
缺少完整认证和执行隔离，不应直接暴露到不可信网络。

## API

公开的 Spike Endpoint：

```text
GET /api/v1/system/health
GET /api/v1/system/capabilities
GET /api/v1/setup/status
POST /api/v1/setup/admin
POST /api/v1/auth/login
```

`POST /api/v1/setup/admin` 仅在数据库没有任何用户时可用，并要求
`X-Setup-Token` 与 `PANEL_SETUP_TOKEN_FILE` 的文件内容匹配。密码使用 Argon2id，
不会生成或保存默认生产凭据。

Session Endpoint：

```text
POST /api/v1/auth/logout
GET /api/v1/me
```

登录设置 `panel_session`（`HttpOnly; SameSite=Lax`）和可读的 `panel_csrf`
Cookie。除登录和首次引导外，用户写请求必须同时提交匹配的 `X-CSRF-Token`。
`PANEL_COOKIE_SECURE` 默认开启，纯 HTTP 本地开发可显式设为 `false`。

主密钥文件是 JSON 密钥环：

```json
{"active_version":2,"keys":{"1":"<32-byte-base64>","2":"<32-byte-base64>"}}
```

加密总是使用 `active_version`，解密按密文保存的 `key_version` 选择历史密钥。

内部 Endpoint：

```text
POST /internal/v1/scheduler/dispatch
POST /internal/v1/leases/recover
POST /internal/v1/workers/{workerId}/heartbeat
POST /internal/v1/workers/{workerId}/claims
POST /internal/v1/workers/{workerId}/attempts/{attemptId}/complete
```

内部 Endpoint 必须携带 `X-Panel-Internal-Token`。

## 质量检查

```bash
make check
```

该命令执行 Rust 格式、Clippy、测试，以及前端 Audit、Lint、类型检查、测试和构建。

仅校验文档、OpenAPI 和契约规则：

```bash
make docs-check
```

## 设计与部署文档

`docs/design/openapi.yaml` 是目标 MVP Contract，不代表当前 Spike 已实现其中全部接口。
文档入口见 [`docs/README.md`](docs/README.md)，包括数据库/页面设计、离线原型、
配置参考、生产与反向代理基线、备份恢复升级 Runbook，以及 amd64/arm64 构建指导。

## 下一阶段

1. 登录、Session、CSRF、RBAC 中间件和首个 Admin 引导。
2. Script/Version/Schedule/Run 的正式 REST API。
3. 实际执行器、日志流和固定摘要 Runtime 镜像。
4. `internet`/`internal` 网络策略执行与部署能力检测。
5. Git 凭据加密、严格 SSH Host Key 校验和青龙一次性导入。
