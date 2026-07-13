import {
  createRouter,
  createWebHistory,
  type RouteRecordRaw,
  type RouterHistory,
} from "vue-router";
import { authStore, type AuthStore } from "./auth";
import { hasPermission } from "./permissions";
import { setupStore, type SetupStore } from "./setup";
import AuthenticatedLayout from "./layouts/AuthenticatedLayout.vue";
import PublicLayout from "./layouts/PublicLayout.vue";
import SetupLayout from "./layouts/SetupLayout.vue";
import ErrorView from "./views/ErrorView.vue";
import ForbiddenView from "./views/ForbiddenView.vue";
import LoginView from "./views/LoginView.vue";
import NotFoundView from "./views/NotFoundView.vue";
import OverviewView from "./views/OverviewView.vue";
import PlaceholderView from "./views/PlaceholderView.vue";
import ProfileSessionsView from "./views/ProfileSessionsView.vue";
import ProfileView from "./views/ProfileView.vue";
import SetupView from "./views/SetupView.vue";

declare module "vue-router" {
  interface RouteMeta {
    public?: boolean;
    permission?: string;
    title?: string;
  }
}

const routes: RouteRecordRaw[] = [
  {
    path: "/error",
    name: "error",
    component: ErrorView,
    meta: { public: true, title: "服务异常" },
  },
  {
    path: "/setup",
    component: SetupLayout,
    meta: { public: true, title: "初始化" },
    children: [{ path: "", name: "setup", component: SetupView }],
  },
  {
    path: "/login",
    component: PublicLayout,
    meta: { public: true, title: "登录" },
    children: [{ path: "", name: "login", component: LoginView }],
  },
  {
    path: "/",
    component: AuthenticatedLayout,
    children: [
      { path: "", redirect: "/overview" },
      {
        path: "overview",
        name: "overview",
        component: OverviewView,
        meta: { title: "系统概览" },
      },
      {
        path: "profile",
        name: "profile",
        component: ProfileView,
        meta: { title: "个人资料" },
      },
      {
        path: "profile/sessions",
        name: "profile-sessions",
        component: ProfileSessionsView,
        meta: { title: "登录会话" },
      },
      {
        path: "scripts",
        name: "scripts",
        component: PlaceholderView,
        props: {
          title: "脚本",
          description: "脚本管理将在后续迭代中提供。",
        },
        meta: { title: "脚本", permission: "scripts.read" },
      },
      {
        path: "schedules",
        name: "schedules",
        component: PlaceholderView,
        props: {
          title: "定时任务",
          description: "定时任务管理将在后续迭代中提供。",
        },
        meta: { title: "定时任务", permission: "schedules.read" },
      },
      {
        path: "forbidden",
        name: "forbidden",
        component: ForbiddenView,
        meta: { title: "无权访问" },
      },
      {
        path: ":pathMatch(.*)*",
        name: "not-found",
        component: NotFoundView,
        meta: { title: "页面不存在" },
      },
    ],
  },
];

export function createAppRouter(
  dependencies: {
    auth?: AuthStore;
    setup?: SetupStore;
    history?: RouterHistory;
  } = {},
) {
  const auth = dependencies.auth ?? authStore;
  const setup = dependencies.setup ?? setupStore;
  const router = createRouter({
    history: dependencies.history ?? createWebHistory(),
    routes,
    scrollBehavior: () => ({ top: 0 }),
  });

  router.beforeEach(async (to) => {
    try {
      await setup.bootstrap();
    } catch {
      return to.name === "error" ? true : { name: "error" };
    }

    if (setup.state.required && to.name !== "setup") {
      return { name: "setup" };
    }
    if (!setup.state.required && to.name === "setup") {
      return { name: "login" };
    }

    await auth.bootstrap();

    if (to.meta.public) {
      if (to.name === "login" && auth.state.status === "authenticated") {
        return { name: "overview" };
      }
      return true;
    }
    if (auth.state.status !== "authenticated") {
      return { name: "login", query: { redirect: to.fullPath } };
    }
    if (!hasPermission(auth.state.user, to.meta.permission)) {
      return { name: "forbidden" };
    }
    return true;
  });

  router.afterEach((to) => {
    document.title = `${to.meta.title ?? "Rust Script Panel"} · Rust Script Panel`;
    requestAnimationFrame(() => {
      document.querySelector<HTMLElement>("#main-content")?.focus();
    });
  });

  return router;
}

export const router = createAppRouter();
