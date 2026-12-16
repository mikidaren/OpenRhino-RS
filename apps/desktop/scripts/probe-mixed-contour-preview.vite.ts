import {fileURLToPath} from "node:url";
import {defineConfig} from "vite";
export default defineConfig({
  root:fileURLToPath(new URL("..",import.meta.url)),
  cacheDir:".mixed-contour-preview-cache",
  build:{rollupOptions:{input:fileURLToPath(new URL("./probe-mixed-contour-preview.html",import.meta.url))}},
});
