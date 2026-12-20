import { defineConfig } from "vite";
import solid from "@solidjs/vite-plugin";

export default defineConfig({
  // Relative, so the build works from any path, such as a GitHub Pages project site.
  base: "./",
  plugins: [solid()],
  build: { target: "es2023" },
});
