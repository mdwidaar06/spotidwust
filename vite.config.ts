import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: host || false, watch: { ignored: ['**/src-tauri/**'] } },
  build: { target: 'chrome110', sourcemap: false },
  test: { environment: 'node' },
} as any);
