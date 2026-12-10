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
          // Shared low-level modules (geometry, bridge, types) must sit BELOW both
          // blueprint-engine and rhino-viewport: blueprint -> geometry and
          // viewport -> geometry/api, so keeping them in a leaf chunk avoids the
          // blueprint-engine <-> rhino-viewport cycle.
          if (normalized.includes("/src/core/geometry/")) {
            return "geometry-core";
          }
          if (normalized.includes("/src/api/")) {
            return "api-bridge";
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
