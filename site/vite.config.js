import { defineConfig } from "vite";

export default defineConfig({
  cacheDir: "node_modules/.vite-site",
  server: { host: "127.0.0.1", port: 1421, strictPort: true },
  build: { outDir: "dist" },
});
