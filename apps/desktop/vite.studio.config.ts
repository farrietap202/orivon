import { copyFileSync, mkdirSync } from 'node:fs';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import pkg from './package.json';

const out = '../android/app/src/main/assets/studio';

// Builds the computer's screens as one script for the Android app (WebView).
export default defineConfig({
  publicDir: false,
  define: { 'process.env.NODE_ENV': '"production"', __APP_VERSION__: JSON.stringify(pkg.version) },
  plugins: [
    react(),
    {
      name: 'brand',
      closeBundle() {
        mkdirSync(`${out}/brand`, { recursive: true });
        copyFileSync('public/brand/tuanimados-avatar.svg', `${out}/brand/tuanimados-avatar.svg`);
      },
    },
  ],
  build: {
    target: ['es2018', 'chrome64'],
    outDir: out,
    emptyOutDir: false,
    lib: { entry: 'src/phone/main.tsx', formats: ['iife'], name: 'OrivonStudio', fileName: () => 'studio.js' },
  },
});
