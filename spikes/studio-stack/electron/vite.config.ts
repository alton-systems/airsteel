// SPDX-License-Identifier: GPL-3.0-or-later
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

// Relative paths: Electron opens the page from a file.
export default defineConfig({
  base: "./",
  plugins: [svelte()],
  build: { target: "es2022" },
  server: { fs: { allow: [".."] } },
});
