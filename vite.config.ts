import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
export default defineConfig({
  plugins: [react()],
  cacheDir: "node_modules/.vite-app",
  server: {
    host: "127.0.0.1", port: 1420, strictPort: true,
    // Tauri and Next.js have their own watchers and large build directories.
    watch: { ignored: ["**/src-tauri/**", "**/site/**", "**/dist-site/**", "**/test-results/**", "**/.native-*.log"] },
  },
  clearScreen: false,
});
