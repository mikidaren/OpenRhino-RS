import {fileURLToPath} from "node:url";
import {mergeConfig} from "vite";
import appConfig from "../vite.config";

// A loopback development probe only. Reuse the real app settings, but don't
// write into the other task-card worktrees' linked npm/Vite optimizer caches.
export default mergeConfig(appConfig,{
  cacheDir:fileURLToPath(new URL("../.mixed-contour-app-preview-cache",import.meta.url)),
  server:{host:"127.0.0.1",strictPort:true,port:18675},
});
