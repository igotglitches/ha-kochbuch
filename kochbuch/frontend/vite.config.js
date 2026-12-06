import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// base './' keeps every asset URL relative, which is required behind the
// Home Assistant ingress proxy (/api/hassio_ingress/<token>/...).
export default defineConfig({
  base: './',
  plugins: [svelte()],
  build: { outDir: '../backend/static', emptyOutDir: true },
  server: { proxy: { '/api': 'http://localhost:8099' } },
});
