import type { CurrentUser } from "./api";
import { hasPermission } from "./permissions";

export interface NavigationItem {
  label: string;
  icon: string;
  to?: string;
  permission?: string;
  planned?: boolean;
}

export interface NavigationGroup {
  label: string;
  items: NavigationItem[];
}

const navigation: NavigationGroup[] = [
  {
    label: "工作台",
    items: [
      { label: "概览", icon: "⌁", to: "/overview" },
      {
        label: "脚本",
        icon: "⌘",
        to: "/scripts",
        permission: "scripts.read",
      },
      {
        label: "定时任务",
        icon: "◷",
        to: "/schedules",
        permission: "schedules.read",
      },
      {
        label: "运行记录",
        icon: "▷",
        permission: "runs.read",
        planned: true,
      },
    ],
  },
  {
    label: "资源",
    items: [
      {
        label: "环境变量",
        icon: "◇",
        permission: "env.read",
        planned: true,
      },
      {
        label: "Git 仓库",
        icon: "⑂",
        permission: "sources.read",
        planned: true,
      },
      {
        label: "青龙迁移",
        icon: "⇄",
        permission: "imports.manage",
        planned: true,
      },
    ],
  },
  {
    label: "团队",
    items: [
      {
        label: "用户与角色",
        icon: "◎",
        permission: "users.manage",
        planned: true,
      },
      {
        label: "审计日志",
        icon: "≣",
        permission: "audit.read",
        planned: true,
      },
    ],
  },
  {
    label: "系统",
    items: [
      {
        label: "通知",
        icon: "◉",
        permission: "settings.manage",
        planned: true,
      },
      {
        label: "Worker 与备份",
        icon: "⬡",
        permission: "settings.manage",
        planned: true,
      },
    ],
  },
  {
    label: "账户",
    items: [
      { label: "个人资料", icon: "◯", to: "/profile" },
      { label: "登录会话", icon: "▣", to: "/profile/sessions" },
    ],
  },
];

export function navigationForUser(
  user: CurrentUser | null,
): NavigationGroup[] {
  return navigation
    .map((group) => ({
      ...group,
      items: group.items.filter((item) =>
        hasPermission(user, item.permission),
      ),
    }))
    .filter((group) => group.items.length > 0);
}
