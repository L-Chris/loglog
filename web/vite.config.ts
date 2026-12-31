import { defineConfig } from "vitest/config"
import react from "@vitejs/plugin-react"

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    proxy: {
      "/api": {
        // 默认代理到本机后端;仅开发时可用环境变量覆盖(如视觉验证用的临时 mock)
        target: process.env.LOGLOG_API_TARGET ?? "http://localhost:8080",
        changeOrigin: true,
      },
    },
  },
  build: {
    outDir: "dist",
  },
  test: {
    environment: "jsdom",
    globals: true,
    env: { TZ: "Asia/Shanghai" },
    setupFiles: ["src/test/setup.ts"],
    css: false,
    restoreMocks: true,
  },
})