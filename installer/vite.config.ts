import path from "node:path";
import { fileURLToPath } from "node:url";

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const installerDir = path.dirname(fileURLToPath(import.meta.url));

export default defineConfig({
  root: installerDir,
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@installer": path.resolve(installerDir, "src"),
      // The launcher's design system, read-only; its components import through `@/`.
      "@": path.resolve(installerDir, "../src"),
    },
  },
  build: {
    outDir: path.resolve(installerDir, "dist"),
    emptyOutDir: true,
  },
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 5174,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**", "**/target/**"],
    },
  },
});
