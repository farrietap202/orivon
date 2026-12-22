import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import pkg from './package.json';

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // Single version source: package.json is synced from the root VERSION file by scripts/bump-version.mjs
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
  },
  server: {
    watch: { ignored: ["**/src-tauri/**"] },
    port: 1420,
    strictPort: true,
  },
});
