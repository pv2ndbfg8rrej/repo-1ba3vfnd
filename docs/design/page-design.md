# 页面与交互详细设计

## 1. 体验目标

- 用户在 3 分钟内完成“创建脚本 → 手动运行 → 查看日志”。
- 首页能快速回答：系统是否健康、哪些任务失败、队列是否积压。
- 所有高风险操作显示影响范围，不依赖模糊的“确定吗”。
- 权限不足时隐藏创建入口，但直接访问 URL 仍由 API 返回 403。
- 敏感值永不回显；用户能明确区分“未设置”和“已设置但已遮罩”。
- 桌面优先，兼容 1024px；移动端支持查看、运行、取消，复杂编辑提示使用桌面。

## 2. 信息架构

```text
/setup/admin
/login
/
  /overview
  /scripts
    /scripts/new
    /scripts/:id
      ?tab=editor
      ?tab=schedules
      ?tab=versions
      ?tab=variables
  /schedules
    /schedules/new
    /schedules/:id
  /runs
    /runs/:id
  /environment
  /repositories
    /repositories/new
    /repositories/:id
  /imports/qinglong
  /notifications
  /team/users
  /team/roles
  /audit
  /system/workers
  /system/backups
  /system/settings
  /profile
  /profile/sessions
```

## 3. 全局布局

### 左侧导航

分组：

1. **工作台**
   - 概览
   - 脚本
   - 定时任务
   - 运行记录
2. **资源**
   - 环境变量
   - Git 仓库
   - 青龙迁移
3. **团队**
   - 用户
   - 角色
   - 审计日志
4. **系统**
   - 通知
   - Worker
   - 备份
   - 设置

导航根据权限隐藏：

- Viewer：概览、脚本、任务、运行记录。
- Operator：Viewer + 运行入口。
- Maintainer：Operator + 环境变量、仓库、迁移。
- Admin：全部。

### 顶栏

- 面包屑。
- 全局搜索：脚本、任务、Run ID。
- Worker/系统状态灯。
- 当前用户菜单：资料、Session、退出。

### 内容区

- 最大宽度页面用于表单；列表和日志页使用全宽。
- 页面标题下方固定放主动作。
- 筛选条件进入 URL Query，刷新和分享后保留。

## 4. 设计 Token

### 颜色

```text
background      #f5f7fb
surface         #ffffff
surface-muted   #f8fafc
text-primary    #172033
text-secondary  #667085
border          #e5eaf2
brand           #4f46e5
brand-hover     #4338ca
success         #16a34a
warning         #d97706
danger          #dc2626
info            #0284c7
code-bg         #0f172a
```

状态不能只使用颜色，必须同时包含文字或图标。

### 间距与圆角

- 基础间距：4px。
- 页面间距：24px。
- Card Padding：20px。
- 控件高度：36px。
- 圆角：8px；Card 12px。

### 字体

- UI：系统字体栈。
- 日志/代码：`JetBrains Mono`, `SFMono-Regular`, `Consolas`, monospace。

## 5. 权限矩阵

| 页面/动作 | Viewer | Operator | Maintainer | Admin |
|---|---:|---:|---:|---:|
| 查看脚本元数据 | 是 | 是 | 是 | 是 |
| 查看脚本内容 | 是 | 是 | 是 | 是 |
| 创建/编辑脚本 | 否 | 否 | 是 | 是 |
| 查看任务和 Run | 是 | 是 | 是 | 是 |
| 手动运行 | 否 | 是 | 是 | 是 |
| 取消 Run | 否 | 是 | 是 | 是 |
| 编辑 Schedule | 否 | 否 | 是 | 是 |
| 管理变量和秘密 | 否 | 否 | 是 | 是 |
| 管理仓库/迁移 | 否 | 否 | 是 | 是 |
| 管理通知通道 | 否 | 否 | 否 | 是 |
| 管理用户/角色 | 否 | 否 | 否 | 是 |
| 查看审计日志 | 否 | 否 | 否 | 是 |
| 系统设置/备份 | 否 | 否 | 否 | 是 |

## 6. 页面规格

## 6.0 首个管理员初始化 `/setup/admin`

- 客户端先调用 `GET /setup/status`；仅 `setup_required=true` 时显示初始化页。
- 提交使用 `POST /setup/admin` 和部署时生成的一次性 `X-Setup-Token`。
- 页面采集用户名、显示名、可选邮箱和密码，不持久化 Setup Token。
- 初始化完成后建立 Session 并立即使 Setup Token 失效。
- 已存在用户时必须返回冲突并跳转登录页，不能覆盖现有管理员。

## 6.1 登录 `/login`

内容：

- 品牌、用户名、密码。
- 登录失败使用统一文案，避免泄露用户是否存在。
- 锁定后显示可重试时间。
- 首次部署跳转初始化管理员页。

状态：

- 正常。
- 提交中。
- 凭据错误。
- 限速。
- 账号锁定。

## 6.2 概览 `/overview`

第一行指标：

- 今日运行次数。
- 成功率。
- 运行中。
- 失败/超时。

主体：

- 24 小时运行趋势。
- 最近失败任务。
- 即将运行。
- Worker 状态。
- 网络隔离能力警告。
- 磁盘和日志容量。

主动作：

- Operator+：`手动运行`。
- Maintainer+：`新建脚本`。

空状态：

- 无脚本时展示三步引导。

## 6.3 脚本列表 `/scripts`

列：

- 名称。
- 语言。
- 来源。
- 当前版本。
- Schedule 数。
- 最近运行状态/时间。
- 启用状态。
- 操作。

筛选：

- 搜索。
- 语言。
- 来源。
- 标签。
- 启用状态。

行操作：

- 查看。
- Operator+：运行。
- Maintainer+：编辑、停用、删除。

删除确认必须说明：

- 脚本被软删除。
- 关联 Schedule 将停用。
- 历史 Run 保留。

## 6.4 脚本详情 `/scripts/:id`

页头：

- 名称、语言、来源、版本、启用状态。
- `运行`、`保存`、更多操作。

Tab：

### 编辑器

- Monaco。
- 语言只读；切换语言通过“迁移运行时”动作。
- 未保存离开保护。
- 保存时填写可选版本说明。
- 保存产生不可变新版本。

### Schedule

- 关联任务列表。
- 快速启停。
- 新建任务。

### 版本

- 版本号、Hash、来源 Commit、作者、时间。
- 比较两个版本。
- 激活历史版本。

### 变量

- 显示继承后的变量名称。
- 标记来源：Global / Script。
- 秘密只显示遮罩。

Git 来源脚本：

- 默认不可直接编辑。
- Maintainer 可“Fork 为本地脚本”。
- 展示仓库、路径和 commit。

## 6.5 Schedule 列表 `/schedules`

列：

- 名称。
- 脚本。
- Cron 和时区。
- 下次执行。
- 并发策略。
- 网络模式。
- 最近结果。
- 启用状态。

动作：

- 启停。
- 立即运行。
- 编辑。
- 查看历史。

Cron 显示人类可读说明，例如“每天 02:00（Asia/Shanghai）”。

## 6.6 Schedule 编辑 `/schedules/:id`

表单分区：

1. 基本信息：脚本、名称、Cron、时区。
2. 执行控制：超时、并发、错过调度、随机延迟。
3. 重试：次数、退避。
4. 网络：
   - `internet` 默认。
   - `none`。
   - `internal`：CIDR/域名白名单，仅 Maintainer/Admin。
5. 参数和变量。

实时侧栏：

- 接下来 5 次触发时间。
- 当前部署是否能强制所选网络策略。
- 不支持时禁止保存并给出原因。

## 6.7 Run 列表 `/runs`

列：

- 状态。
- 脚本/任务。
- 触发方式。
- 发起人。
- 开始时间。
- 耗时。
- Attempt。
- Worker。

筛选：

- 状态。
- 脚本。
- 时间范围。
- 触发方式。

运行中行每 5 秒刷新；页面不可见时降低频率。

## 6.8 Run 详情 `/runs/:id`

布局：

- 顶部状态与动作。
- 左侧运行元数据。
- 右侧实时日志。

元数据：

- Run ID，一键复制。
- Script Version。
- Runtime Digest。
- Network Mode。
- Trigger。
- Worker。
- 时间和退出码。

日志：

- SSE 实时追加。
- 自动滚动可关闭。
- stdout/stderr 视觉区分，但下载保持原始顺序。
- 搜索、换行、复制、下载。
- 断线后使用 Last-Event-ID 恢复。
- 截断时显示明确 Banner。

动作：

- Running：取消。
- Failed/Timed out：重试。
- 任何状态：打开绑定 Script Version。

## 6.9 环境变量 `/environment`

按 Scope 分 Tab：

- Global。
- Script。
- Schedule。

列：

- 名称。
- Scope。
- 遮罩值。
- Secret。
- 启用。
- 更新时间。

编辑 Drawer：

- 名称。
- 值。
- Secret。
- 启用。

已存在秘密打开编辑时：

- Value 输入为空。
- 文案：“留空保持原值；输入新值将替换。”
- 不提供显示原值按钮。

## 6.10 Git 仓库 `/repositories`

卡片/表格：

- 名称和 Remote Host。
- 分支。
- 凭据类型。
- 最近 Commit。
- 最近同步。
- 同步状态。

创建向导：

1. URL 和分支。
2. 凭据：
   - Public。
   - HTTPS Token。
   - SSH Deploy Key。
3. SSH Host 指纹确认。
4. 路径、白名单、黑名单、扩展名。
5. 连接测试。
6. 首次 dry-run。

Token/私钥提交后不可再次查看。

仓库详情：

- 脚本变更预览。
- 同步历史。
- 凭据轮换。
- 手动同步。

## 6.11 青龙迁移 `/imports/qinglong`

Stepper：

1. 上传导出包。
2. 分析。
3. Dry-run 报告。
4. 选择项目。
5. Apply。
6. 对象映射和告警。

报告分组：

- 可直接导入。
- 需调整。
- 不支持。
- 重复。

Apply 前：

- 显示将创建对象数量。
- 明确自动备份。
- 要求输入当前用户名确认。

## 6.12 用户 `/team/users`

列：

- 用户名。
- 显示名。
- 角色。
- 状态。
- 最后登录。

动作：

- 创建。
- 分配角色。
- 停用/启用。
- 重置密码。
- 撤销 Session。

最后一个 Admin：

- 停用、删除、移除 Admin 的控件禁用。
- Tooltip 说明原因。
- API 仍做最终校验。

## 6.13 角色 `/team/roles`

四个预置角色卡片 + 权限矩阵。

- Permission 按资源分组。
- 修改权限显示受影响用户数。
- 保存后提示受影响用户 Session 将刷新/撤销。
- 禁止删除系统角色。

## 6.14 审计 `/audit`

列：

- 时间。
- 操作者。
- 动作。
- 对象。
- 结果。
- 来源 IP。
- Request ID。

详情 Drawer：

- 脱敏 Metadata JSON。
- 前后事件 Hash。

支持导出当前筛选结果。

## 6.15 通知 `/notifications`

- 通道名称、类型、触发事件、最近投递、状态。
- 首版支持 Webhook；Email 延后。
- Webhook URL 和 Signing Secret 为 write-only。
- 创建、轮换和发送测试通知仅限 Admin。
- 测试动作使用 `Idempotency-Key`，结果进入投递历史。

## 6.16 Worker `/system/workers`

卡片：

- 在线状态。
- 类型。
- 支持语言。
- 活跃/最大并发。
- 版本。
- 心跳。
- 网络能力。

离线 Worker 显示其 Lease 回收进度。

## 6.17 备份 `/system/backups`

- 创建备份。
- 备份历史、大小、版本、校验状态。
- 下载。
- 恢复只提供 CLI 指引，MVP 不在 Web 上直接执行破坏性恢复。

## 6.18 设置 `/system/settings`

- 部署 Profile、架构和版本信息。
- Worker 与网络策略强制能力。
- Run、日志和同步历史保留策略；审计事件在 MVP 中永久保留且只读展示。
- CSRF、秘密加密和 SSH Host Key 校验状态。
- 能力信息只读；保留策略等可变设置使用 `If-Match` 保存。

## 7. 全局交互模式

### 加载

- 首屏使用 Skeleton。
- 表格筛选保留旧数据并显示局部 Loading。
- 写操作按钮在提交中禁用，避免重复。

### 空状态

空状态必须包含：

- 为什么为空。
- 下一步动作。
- 权限不足时不显示不可执行动作。

### 错误

映射 `application/problem+json`：

| Code | UI |
|---|---|
| `validation_error` | 字段错误 + 顶部摘要 |
| `forbidden` | 403 页面或动作 Toast |
| `precondition_failed` | 提示资源已被修改，允许刷新比较 |
| `precondition_required` | 阻止提交并记录客户端未发送 `If-Match` |
| `network_policy_unsupported` | 禁止运行并链接 Worker 能力 |
| `last_admin_required` | 高风险控件禁用并解释 |
| `secret_decryption_failed` | 阻止执行，提示管理员检查主密钥 |

### 乐观锁

编辑页加载 `row_version`，保存时发送 `If-Match`。

收到 412：

1. 保留用户本地修改。
2. 拉取服务端最新版本。
3. 展示差异。
4. 用户选择放弃或基于新版重新应用。

### 幂等

创建、运行、取消、同步、导入、备份动作由前端生成 UUID 作为 `Idempotency-Key`。
网络超时可以使用同一个 Key 重试。

### 危险操作

确认弹窗必须描述结果：

- 删除什么。
- 关联对象如何处理。
- 是否可恢复。

只有备份恢复、批量删除和迁移 Apply 使用输入名称确认。

## 8. 响应式策略

### >= 1280px

- 展开侧栏。
- Run 详情双栏。
- 表格显示完整列。

### 768–1279px

- 可折叠侧栏。
- 隐藏次要表格列。
- Run 日志移到下方。

### < 768px

- 抽屉导航。
- 表格切换为卡片。
- 支持查看、运行、取消、启停。
- Monaco、权限矩阵和迁移 Apply 提示使用桌面端。

## 9. 可访问性

- 键盘可访问所有动作。
- 可见焦点。
- 表单 Label 与错误关联。
- 日志区域设置合适的 `aria-live`，避免每行朗读造成干扰。
- 状态不只依赖颜色。
- 对比度满足 WCAG AA。
- `prefers-reduced-motion` 下关闭非必要动画。

## 10. 前端模块

```text
src/
  app/
    router/
    providers/
    layouts/
  api/
    generated/
    client.ts
    errors.ts
  auth/
  overview/
  scripts/
  schedules/
  runs/
  environment/
  repositories/
  imports/
  notifications/
  team/
  audit/
  system/
  shared/
    components/
    composables/
    permissions/
    formatters/
```

原则：

- 服务端状态放 Vue Query，不复制到 Pinia。
- Pinia 只保存当前用户、主题和导航偏好。
- 页面按 Feature 分包。
- Permission Guard 仅改善 UX，API 才是安全边界。
- API Client 从 `openapi.yaml` 生成或做编译期一致性校验。

## 11. 原型覆盖范围

随附 `prototype.html` 覆盖：

- 概览。
- 脚本列表和脚本编辑器。
- Schedule。
- Run 列表与日志详情。
- 环境变量。
- Git 仓库。
- 青龙迁移。
- 用户和审计。
- Worker 状态。
- 权限角色切换演示。

原型只验证信息架构和关键交互，不代表最终视觉稿或生产代码。
