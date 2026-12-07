import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// Tauri expects a fixed dev port and must not clear its own log output.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  // Not watching src-tauri: cargo rewrites thousands of files in target/ while
  // `tauri dev` builds, which stalled the dev server (island stuck on about:blank).
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  build: { target: "es2022" },
  test: { environment: "node" },
});
