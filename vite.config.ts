import { defineConfig } from "vite";

// Two entry points: the notch overlay (index.html) and the settings window.
export default defineConfig({
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "safari15",
    emptyOutDir: true,
    rollupOptions: {
      input: { notch: "index.html", settings: "settings.html" },
    },
  },
});
