import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
      // 保留原 Wails 绑定调用签名，传输层替换为 Tauri。
      "@wailsio/runtime": fileURLToPath(new URL("./runtime/index.ts", import.meta.url)),
    },
    // 避免仓库根目录出现第二套 node_modules 时加载两份 React。
    dedupe: ["react", "react-dom"],
  },
  build: { emptyOutDir: true },
  server: {
    host: "127.0.0.1",
    port: Number(process.env.TAURI_DEV_PORT) || 1420,
    strictPort: true,
  },
  plugins: [react(), tailwindcss()],
});
