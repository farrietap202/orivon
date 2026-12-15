#!/usr/bin/env node
// Single source of truth for the Orivon version: the root VERSION file.
//
//   node scripts/bump-version.mjs 0.2.3     -> writes VERSION and syncs every manifest
//   node scripts/bump-version.mjs --sync    -> re-syncs manifests from the current VERSION
//   node scripts/bump-version.mjs --check [v0.2.3]
//                                           -> exits 1 if any manifest differs from VERSION
//                                              (and, if given, from the release tag)
//
// Android reads VERSION directly in app/build.gradle.kts, the Rust crates use the
// workspace version (env!("CARGO_PKG_VERSION")), and the desktop UI receives it from
// package.json through Vite's __APP_VERSION__ define. So these files are the only
// places a version number is written.
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const p = (rel) => join(root, rel);
const SEMVER = /^\d+\.\d+\.\d+$/;

const OWN_CRATES = ['orivon-core', 'orivon-api', 'orivon-installer', 'orivon-desktop'];

/** Each target: [file, read(text) -> version, write(text, v) -> text] */
const targets = [
  [
    'Cargo.toml',
    (t) => t.match(/\[workspace\.package\][^[]*?\nversion = "([^"]+)"/)?.[1],
    (t, v) => t.replace(/(\[workspace\.package\][^[]*?\nversion = ")[^"]+(")/, `$1${v}$2`),
  ],
  [
    'apps/desktop/src-tauri/Cargo.toml',
    (t) => t.match(/\[package\][^[]*?\nversion = "([^"]+)"/)?.[1],
    (t, v) => t.replace(/(\[package\][^[]*?\nversion = ")[^"]+(")/, `$1${v}$2`),
  ],
  [
    'apps/desktop/src-tauri/tauri.conf.json',
    (t) => JSON.parse(t).version,
    (t, v) => t.replace(/("version":\s*")[^"]+(")/, `$1${v}$2`),
  ],
  [
    'apps/desktop/package.json',
    (t) => JSON.parse(t).version,
    (t, v) => t.replace(/("version":\s*")[^"]+(")/, `$1${v}$2`),
  ],
  [
    'apps/desktop/package-lock.json',
    (t) => JSON.parse(t).version,
    (t, v) => {
      const j = JSON.parse(t);
      j.version = v;
      if (j.packages && j.packages['']) j.packages[''].version = v;
      return JSON.stringify(j, null, 2) + '\n';
    },
  ],
  ...['Cargo.lock', 'apps/desktop/src-tauri/Cargo.lock'].map((lock) => [
    lock,
    (t) => {
      const found = new Set(
        OWN_CRATES.map((c) => t.match(new RegExp(`name = "${c}"\\nversion = "([^"]+)"`))?.[1]).filter(Boolean),
      );
      return found.size === 1 ? [...found][0] : `mixed(${[...found].join(',')})`;
    },
    (t, v) =>
      OWN_CRATES.reduce(
        (acc, c) => acc.replace(new RegExp(`(name = "${c}"\\nversion = ")[^"]+(")`, 'g'), `$1${v}$2`),
        t,
      ),
  ]),
];

function readVersionFile() {
  return readFileSync(p('VERSION'), 'utf8').trim();
}

function sync(v) {
  for (const [file, , write] of targets) {
    const before = readFileSync(p(file), 'utf8');
    const eol = before.includes('\r\n') ? '\r\n' : '\n';
    const after = write(before.replace(/\r\n/g, '\n'), v).replace(/\n/g, eol);
    if (after !== before) {
      writeFileSync(p(file), after);
      console.log(`  updated ${file}`);
    }
  }
}

function check(expected) {
  let ok = true;
  for (const [file, read] of targets) {
    const got = read(readFileSync(p(file), 'utf8').replace(/\r\n/g, '\n'));
    if (got !== expected) {
      console.error(`  MISMATCH ${file}: ${got} (expected ${expected})`);
      ok = false;
    }
  }
  return ok;
}

const [arg, tagArg] = process.argv.slice(2);

if (arg === '--check') {
  const v = readVersionFile();
  let ok = SEMVER.test(v);
  if (!ok) console.error(`VERSION "${v}" is not MAJOR.MINOR.PATCH`);
  if (tagArg && tagArg.replace(/^refs\/tags\//, '').replace(/^v/, '') !== v) {
    console.error(`Release tag ${tagArg} does not match VERSION ${v}`);
    ok = false;
  }
  ok = check(v) && ok;
  console.log(ok ? `All manifests at ${v}` : 'Version check failed');
  process.exit(ok ? 0 : 1);
} else if (arg === '--sync' || arg === undefined) {
  const v = readVersionFile();
  console.log(`Syncing manifests to VERSION ${v}`);
  sync(v);
} else {
  const v = arg.replace(/^v/, '');
  if (!SEMVER.test(v)) {
    console.error(`"${arg}" is not MAJOR.MINOR.PATCH`);
    process.exit(1);
  }
  writeFileSync(p('VERSION'), v + '\n');
  console.log(`VERSION -> ${v}`);
  sync(v);
}
