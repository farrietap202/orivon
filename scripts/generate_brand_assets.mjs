// Rebuilds every icon of the app from apps/desktop/public/brand/orivon-icon.svg.
// The Android icon is a vector: apps/android/app/src/main/res/drawable/ic_orivon_*.xml
import { execSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const desktop = path.resolve(import.meta.dirname, '../apps/desktop');
const out = fs.mkdtempSync(path.join(os.tmpdir(), 'orivon-icons-'));
execSync(`npx tauri icon public/brand/orivon-icon.svg -o "${out}"`, { cwd: desktop, stdio: 'inherit' });
for (const f of ['32x32.png', '128x128.png', '128x128@2x.png', 'icon.ico', 'icon.icns', 'icon.png']) fs.copyFileSync(path.join(out, f), path.join(desktop, 'src-tauri/icons', f));
fs.copyFileSync(path.join(out, 'icon.png'), path.join(desktop, 'public/brand/orivon-512.png'));
