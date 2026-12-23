import { defineConfig } from "vitepress";

const repository = process.env.GITHUB_REPOSITORY?.split("/")[1];
const isProjectPages = repository && !repository.endsWith(".github.io");
const base = process.env.GITHUB_ACTIONS && isProjectPages ? `/${repository}/` : "/";

export default defineConfig({
  title: "LiliaGithub",
  description: "An inbox and workbench for developers who maintain many repositories.",
  base,
  themeConfig: {
    nav: [{ text: "产品定位", link: "/product" }, { text: "开发启动", link: "/guide/development" }],
    sidebar: [
      { text: "产品定位与路线图", link: "/product" },
      {
        text: "指南",
        items: [
          { text: "开发启动", link: "/guide/development" },
          { text: "GitHub 个人账号与组织", link: "/guide/github-owners" },
        ],
      },
      {
        text: "设计",
        items: [
          { text: "整体检查与 NanaUI 迁移", link: "/design/native-desktop-migration" },
          { text: "Agent Debug Harness", link: "/design/agent-debug-harness" },
        ],
      },
    ],
    socialLinks: [],
  },
});
