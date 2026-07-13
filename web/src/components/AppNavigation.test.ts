import { mount } from "@vue/test-utils";
import { describe, expect, it } from "vitest";
import { createMemoryHistory, createRouter } from "vue-router";
import type { CurrentUser } from "../api";
import AppNavigation from "./AppNavigation.vue";

const viewer: CurrentUser = {
  id: "viewer",
  username: "viewer",
  display_name: "Viewer",
  email: null,
  roles: ["Viewer"],
  permissions: [],
  row_version: 1,
};

async function mountNavigation(open: boolean) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: "/:pathMatch(.*)*", component: { template: "<div />" } }],
  });
  await router.push("/overview");
  await router.isReady();
  return mount(AppNavigation, {
    props: { user: viewer, open },
    global: { plugins: [router] },
  });
}

describe("mobile navigation", () => {
  it("shows the drawer scrim only while open", async () => {
    const wrapper = await mountNavigation(false);
    expect(wrapper.find(".drawer-scrim").exists()).toBe(false);

    await wrapper.setProps({ open: true });

    expect(wrapper.find(".app-sidebar").classes()).toContain("open");
    expect(wrapper.find(".drawer-scrim").exists()).toBe(true);
  });

  it("closes from the scrim and Escape key", async () => {
    const wrapper = await mountNavigation(true);

    await wrapper.find(".drawer-scrim").trigger("click");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));

    expect(wrapper.emitted("close")).toHaveLength(2);
  });
});
