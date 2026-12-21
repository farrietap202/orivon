import { defineConfig } from 'vite';

// Builds the isometric office as one script for the Android app (WebView, file://).
export default defineConfig({
  publicDir: false,
  build: {
    // phones with an old Android System WebView (Android 8-10)
    target: ['es2018', 'chrome64'],
    outDir: '../android/app/src/main/assets/office',
    emptyOutDir: false,
    lib: {
      entry: 'src/office/standalone.ts',
      formats: ['iife'],
      name: 'OrivonOfficeBundle',
      fileName: () => 'office.js',
    },
  },
});
