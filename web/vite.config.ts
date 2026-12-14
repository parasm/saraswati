import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// The dev server proxies /api to a running `saraswati serve` (SARASWATI_API overrides the address).
const api = process.env.SARASWATI_API ?? 'http://127.0.0.1:7777';

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      // The backend refuses requests whose Host header is not its own address, so the proxy
      // rewrites it (changeOrigin).
      '/api': { target: api, changeOrigin: true },
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    target: 'es2022',
    chunkSizeWarningLimit: 900,
  },
});
