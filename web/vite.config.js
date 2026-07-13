import { defineConfig } from 'vite';

export default defineConfig({
  // Relative asset paths so the static bundle works from any mount point.
  base: './',
  build: {
    target: 'es2022',
  },
  server: {
    port: 5173,
  },
});
