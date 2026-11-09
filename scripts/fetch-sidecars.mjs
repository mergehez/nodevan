#!/usr/bin/env node
/**
 * Downloads the Darwin sidecars used by Nodevan and names them with the
 * target triple Tauri expects for `externalBin`.
 *
 *   node scripts/fetch-sidecars.mjs [--force]
 *
 * Caddy  → https://github.com/caddyserver/caddy/releases
 * Mailpit → https://github.com/axllent/mailpit/releases
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const force = process.argv.includes("--force");
const arch = process.arch;
const triple = arch === "arm64" ? "aarch64-apple-darwin" : "x86_64-apple-darwin";
const caddyArch = arch === "arm64" ? "arm64" : "amd64";
const mailpitArch = arch === "arm64" ? "arm64" : "amd64";

const root = path.resolve(import.meta.dirname, "..");
const binDir = path.join(root, "src-tauri", "binaries");

async function githubLatest(repo) {
  const response = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, {
    headers: { "User-Agent": "nodevan-sidecar-fetcher" },
  });
  if (!response.ok) throw new Error(`GitHub API ${repo}: ${response.status}`);
  return response.json();
}

async function download(url, destination) {
  const response = await fetch(url, {
    redirect: "follow",
    headers: { "User-Agent": "nodevan-sidecar-fetcher" },
  });
  if (!response.ok) throw new Error(`Download failed ${response.status}: ${url}`);
  const buffer = Buffer.from(await response.arrayBuffer());
  fs.writeFileSync(destination, buffer);
  console.log(`  downloaded ${(buffer.length / 1024 / 1024).toFixed(1)} MB`);
}

async function install({ name, repo, assetPattern, binaryName }) {
  const target = path.join(binDir, `${name}-${triple}`);
  if (fs.existsSync(target) && !force) {
    console.log(`✓ ${name} already present (${path.relative(root, target)})`);
    return;
  }

  const release = await githubLatest(repo);
  const asset = release.assets.find((entry) => assetPattern.test(entry.name));
  if (!asset) {
    const names = release.assets.map((entry) => entry.name).join(", ");
    throw new Error(`No ${name} asset matched ${assetPattern}. Assets: ${names}`);
  }

  console.log(`↓ ${name} ${release.tag_name} → ${asset.name}`);
  const workDir = fs.mkdtempSync(path.join(os.tmpdir(), `nodevan-${name}-`));
  const archive = path.join(workDir, asset.name);
  try {
    await download(asset.browser_download_url, archive);
    execFileSync("/usr/bin/tar", ["-xzf", archive, "-C", workDir], { stdio: "inherit" });
    const extracted = path.join(workDir, binaryName);
    if (!fs.existsSync(extracted)) {
      throw new Error(`${binaryName} missing from ${asset.name}`);
    }
    fs.copyFileSync(extracted, target);
    fs.chmodSync(target, 0o755);
    execFileSync(target, ["version"], { stdio: "ignore" });
    console.log(`✓ ${name} → ${path.relative(root, target)}`);
  } finally {
    fs.rmSync(workDir, { recursive: true, force: true });
  }
}

fs.mkdirSync(binDir, { recursive: true });
console.log(`Fetching macOS sidecars for ${triple}…`);

await install({
  name: "caddy",
  repo: "caddyserver/caddy",
  assetPattern: new RegExp(`^caddy_[\\d.]+_mac_${caddyArch}\\.tar\\.gz$`),
  binaryName: "caddy",
});

await install({
  name: "mailpit",
  repo: "axllent/mailpit",
  assetPattern: new RegExp(`^mailpit-darwin-${mailpitArch}\\.tar\\.gz$`),
  binaryName: "mailpit",
});

console.log("\nSidecars ready. MySQL is intentionally not bundled:");
console.log("  brew install mysql   # DBngin and custom binaries are also detected");
