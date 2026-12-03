import { defineConfig } from 'vite';
import solidPlugin from 'vite-plugin-solid';

export default defineConfig({
  plugins: [solidPlugin()],
  build: {
    target: 'esnext',
    modulePreload: { polyfill: false },
    outDir: 'dist',
    emptyOutDir: true,
  },
  resolve: {
    conditions: ['browser'],
  },
  server: {
    port: 5173,
    strictPort: true,
    fs: {
      allow: ['..', '../..'],
    },
  },
});
