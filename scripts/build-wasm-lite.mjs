#!/usr/bin/env node
// 构建 osu-beatmap-preview-wasm-lite 并生成 pkg 产物。
//
// 用法：
//   node scripts/build-wasm-lite.mjs           # 编译 WASM 并运行 wasm-bindgen
//   node scripts/build-wasm-lite.mjs --package # 同时生成 package.json、复制 LICENSE 并校验包内容
//   node scripts/build-wasm-lite.mjs --release # 同时在 pkg 目录运行 npm pack 输出 tgz

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, '..');
const crateDir = path.join(repoRoot, 'crates/osu-beatmap-preview-wasm-lite');
const outDir = path.join(crateDir, 'pkg');
const wasmFile = path.join(
  repoRoot,
  'target/wasm32-unknown-unknown/release/osu_beatmap_preview_wasm_lite.wasm',
);

const args = new Set(process.argv.slice(2));
const doPackage = args.has('--package') || args.has('--release');
const doRelease = args.has('--release');

const packageName = process.env.OSU_PREVIEW_PKG_NAME || '@your-scope/osu-preview';
const packageVersion = process.env.OSU_PREVIEW_PKG_VERSION || readWorkspaceVersion() || '0.1.0';

const lockedVersion = readLockedWasmBindgenVersion();
if (lockedVersion) {
  const installed = spawnSync('wasm-bindgen', ['--version'], { encoding: 'utf8' });
  if (installed.error || installed.status !== 0) {
    fail(
      '找不到 wasm-bindgen。请安装与 Cargo.lock 一致的版本：\n' +
        `  cargo install wasm-bindgen-cli --version ${lockedVersion} --locked`,
    );
  }
  const actual = installed.stdout.trim();
  if (!actual.endsWith(lockedVersion)) {
    console.warn(
      `警告：wasm-bindgen 版本（${actual}）与 Cargo.lock 中的 ${lockedVersion} 不一致，可能失败。`,
    );
  }
}

run('cargo', [
  'build',
  '--locked',
  '--release',
  '--package',
  'osu-beatmap-preview-wasm-lite',
  '--target',
  'wasm32-unknown-unknown',
]);

if (!fs.existsSync(wasmFile)) {
  fail(
    '没有找到 wasm 产物，请确认已安装 wasm32-unknown-unknown 目标：\n' +
      '  rustup target add wasm32-unknown-unknown',
  );
}

fs.mkdirSync(outDir, { recursive: true });
run('wasm-bindgen', [
  wasmFile,
  '--target',
  'web',
  '--out-dir',
  outDir,
  '--out-name',
  'index',
]);

const wasmStat = fs.statSync(path.join(outDir, 'index_bg.wasm'));
console.log(
  `wasm-lite 产物已生成：${path.relative(repoRoot, outDir)} ` +
    `(index_bg.wasm = ${(wasmStat.size / 1024).toFixed(1)} KiB)`,
);

if (doPackage) {
  const pkgJson = {
    name: packageName,
    version: packageVersion,
    type: 'module',
    types: './index.d.ts',
    exports: {
      '.': {
        types: './index.d.ts',
        import: './index.js',
      },
      './wasm': './index_bg.wasm',
    },
    files: [
      'index.js',
      'index.d.ts',
      'index_bg.wasm',
      'index_bg.wasm.d.ts',
      'LICENSE',
    ],
  };
  fs.writeFileSync(
    path.join(outDir, 'package.json'),
    JSON.stringify(pkgJson, null, 2) + '\n',
    'utf8',
  );
  const licenseSrc = path.join(repoRoot, 'LICENSE');
  if (fs.existsSync(licenseSrc)) {
    fs.copyFileSync(licenseSrc, path.join(outDir, 'LICENSE'));
  }

  for (const required of ['index.js', 'index.d.ts', 'index_bg.wasm', 'index_bg.wasm.d.ts', 'package.json']) {
    if (!fs.existsSync(path.join(outDir, required))) {
      fail(`包内容缺失：${required}`);
    }
  }
  console.log(`package-lite 已就绪：${packageName}@${packageVersion}`);
}

if (doRelease) {
  const result = spawnSync('npm', ['pack'], {
    cwd: outDir,
    encoding: 'utf8',
    shell: false,
  });
  if (result.error) fail(`执行 npm pack 失败：${result.error.message}`);
  if (result.status !== 0) {
    process.stderr.write(result.stderr || '');
    fail(`npm pack 退出码 ${result.status}`);
  }
  const packedName = result.stdout.trim().split('\n').pop()?.trim();
  if (packedName) {
    const targetName = `osu-preview-${packageVersion}.tgz`;
    const srcPath = path.join(outDir, packedName);
    const dstPath = path.join(outDir, targetName);
    if (srcPath !== dstPath && fs.existsSync(srcPath)) {
      fs.renameSync(srcPath, dstPath);
    }
    console.log(`release-lite 已生成：${path.relative(repoRoot, dstPath)}`);
  }
}

function run(command, cmdArgs) {
  const result = spawnSync(command, cmdArgs, { cwd: repoRoot, stdio: 'inherit', shell: false });
  if (result.error) fail(`执行 ${command} 失败：${result.error.message}`);
  if (result.status !== 0) fail(`${command} 退出码 ${result.status}`);
}

function readLockedWasmBindgenVersion() {
  try {
    const lock = fs.readFileSync(path.join(repoRoot, 'Cargo.lock'), 'utf8');
    const match = /name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock);
    return match?.[1] ?? null;
  } catch {
    return null;
  }
}

function readWorkspaceVersion() {
  try {
    const cargo = fs.readFileSync(path.join(repoRoot, 'Cargo.toml'), 'utf8');
    const match = /\[workspace\.package\][\s\S]*?version\s*=\s*"([^"]+)"/.exec(cargo);
    return match?.[1] ?? null;
  } catch {
    return null;
  }
}

function fail(message) {
  console.error(message);
  process.exit(1);
}
