import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    // WebView2 on Windows, WKWebView on macOS 12
    target: ["chrome105", "safari15"],
    // The content security policy doesn't allow data URLs.
    assetsInlineLimit: 0,
  },
});
