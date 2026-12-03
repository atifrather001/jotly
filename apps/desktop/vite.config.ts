import { defineConfig } from 'vite';
import solidPlugin from 'vite-plugin-solid';

export default defineConfig({
  plugins: [solidPlugin()],
  build: {
    target: 'esnext',
    polyfillModulePreload: false,
    outDir: 'dist',
    emptyOutDir: true,
  },
  resolve: {
    conditions: ['development', 'browser'],
  },
  server: {
    port: 5173,
    strictPort: true,
    fs: {
      allow: ['..', '../..'],
    },
  },
});
