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
  build: {
    emptyOutDir: true,
    rollupOptions: {
      output: {
        /**
         * 把使用频繁但很少变动的第三方库拆成独立 chunk：
         * - 首屏可并行下载，而不是串行等待一个 1.4MB 的大包；
         * - 应用代码更新时这些 chunk 不变，命中强缓存，二次启动更快；
         * - 单个 chunk 体积变小，解析耗时下降，首帧更早出现。
         *
         * 注意：Vite 8（rolldown）只支持函数形式的 manualChunks。
         */
        manualChunks(id: string) {
          if (!id.includes("node_modules")) return undefined;
          if (/node_modules\/(react|react-dom|scheduler)\//.test(id)) return "vendor-react";
          if (/node_modules\/(motion|framer-motion|motion-dom|motion-utils)\//.test(id)) return "vendor-motion";
          if (/node_modules\/lucide-react\//.test(id)) return "vendor-icons";
          return undefined;
        },
      },
    },
  },
  server: {
    host: "127.0.0.1",
    port: Number(process.env.TAURI_DEV_PORT) || 1420,
    strictPort: true,
  },
  plugins: [react(), tailwindcss()],
});
