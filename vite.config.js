import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import process from 'node:process';
import { defineConfig } from 'vite';
import { sveltekit } from '@sveltejs/kit/vite';

const host = process.env.TAURI_DEV_HOST;

export default defineConfig(async () => ({
  plugins: [sveltekit({
    adapter: adapter({ fallback: 'index.html' }),
    preprocess: vitePreprocess(),
    version: { pollInterval: 0 },
  })],
  clearScreen: false,
  server: {
    port: 9034,
    strictPort: true,
    host: host || false,
    hmr: host
      ? { protocol: 'ws', host, port: 9035 }
      : undefined,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
}));
