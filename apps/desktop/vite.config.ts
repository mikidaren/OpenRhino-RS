import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  base: process.env.VITE_BASE_URL || "/",
  plugins: [react()],
  build: {
    chunkSizeWarningLimit: 700,
    rollupOptions: {
      output: {
        manualChunks(id) {
          const normalized = id.replace(/\\/g, "/");

          if (/\/node_modules\/(three)(\/|$)/.test(normalized)) {
            return "three-vendor";
          }
          if (
            /\/node_modules\/(react|react-dom|scheduler|lucide-react)(\/|$)/.test(
              normalized,
            )
          ) {
            return "react-vendor";
          }
          if (normalized.includes("/src/core/blueprint/")) {
            return "blueprint-engine";
          }
          if (
            normalized.includes("/src/rhino/") ||
            normalized.includes("/src/viewport/")
          ) {
            return "rhino-viewport";
          }
        },
      },
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
