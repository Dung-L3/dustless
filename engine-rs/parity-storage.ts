import { execFileSync } from "node:child_process";
import { mkdirSync, symlinkSync, utimesSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

// KiB and written for real: largefiles counts allocated blocks, so a sparse file would measure 0 (DECISIONS 214).
const KiB = 1024;
const PINNED = 1_680_674_828;

function plist(id: string, name: string, display?: string): string {
  const shown = display ? `<key>CFBundleDisplayName</key><string>${display}</string>` : "";
  return `<?xml version="1.0"?>\n<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>${id}</string><key>CFBundleName</key><string>${name}</string>${shown}</dict></plist>\n`;
}

export function app(home: string, id: string, name: string, display?: string, binary = false): string {
  const bundle = join(home, "Applications", `${name}.app`);
  mkdirSync(join(bundle, "Contents", "MacOS"), { recursive: true });
  const info = join(bundle, "Contents", "Info.plist");
  writeFileSync(info, plist(id, name, display));
  if (binary) execFileSync("/usr/bin/plutil", ["-convert", "binary1", info]);
  writeFileSync(join(bundle, "Contents", "MacOS", name), "#!/bin/sh\n".repeat(40));
  return bundle;
}

export function leftover(home: string, id: string, rel: string, bytes = 700): string {
  const full = join(home, "Library", rel.replace("{id}", id));
  if (full.endsWith(".plist") || full.endsWith(".binarycookies")) {
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, "x".repeat(bytes));
  } else {
    mkdirSync(full, { recursive: true });
    writeFileSync(join(full, "cache.bin"), "y".repeat(bytes));
    mkdirSync(join(full, "sub"), { recursive: true });
    writeFileSync(join(full, "sub", "more.bin"), "z".repeat(bytes / 2));
  }
  return full;
}

const ALL = [
  "Application Support/{id}",
  "Caches/{id}",
  "Preferences/{id}.plist",
  "Logs/{id}",
  "Saved Application State/{id}.savedState",
  "Containers/{id}",
  "Group Containers/{id}",
  "WebKit/{id}",
  "HTTPStorages/{id}",
  "Application Scripts/{id}",
  "LaunchAgents/{id}.plist",
  "Cookies/{id}.binarycookies",
];

export function buildApps(home: string): void {
  app(home, "com.example.alpha", "alpha", "Alpha Display");
  app(home, "com.example.beta", "Beta", undefined, true);
  app(home, "com.example.gamma", "Gamma");
  app(home, "com.apple.fake", "Fake Apple");
  app(home, "com.example.zed", "Zed");
  mkdirSync(join(home, "Applications", "NoPlist.app"), { recursive: true });
  mkdirSync(join(home, "Applications", "plain-folder"), { recursive: true });
  for (const rel of ALL) leftover(home, "com.example.alpha", rel);
  for (const rel of ALL.slice(0, 4)) leftover(home, "com.example.beta", rel, 1200);
  leftover(home, "com.apple.fake", "Caches/{id}");
  leftover(home, "com.example.gamma", "Caches/{id}");
  leftover(home, "com.example.gamma", "Logs/{id}");
}

export function buildRetry(home: string): void {
  buildApps(home);
  execFileSync("rm", ["-rf", join(home, "Applications", "alpha.app")]);
}

export function buildCollision(home: string): void {
  buildApps(home);
  mkdirSync(join(home, ".Trash", "Gamma.app"), { recursive: true });
  mkdirSync(join(home, ".Trash", "Gamma.app.1"), { recursive: true });
  writeFileSync(join(home, ".Trash", "com.example.gamma"), "old");
}

let stamped = 0;

function plant(path: string, bytes: number, mtime = PINNED + stamped * 3_600 + 0.123): void {
  stamped += 1;
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, Buffer.alloc(bytes));
  utimesSync(path, mtime, mtime);
}

export function buildLarge(home: string): void {
  stamped = 0;
  plant(join(home, "Downloads", "film.mov"), 300 * KiB, PINNED);
  plant(join(home, "Downloads", "backup.tar"), 260 * KiB);
  plant(join(home, "Downloads", "twin-a.bin"), 220 * KiB);
  plant(join(home, "Downloads", "twin-b.bin"), 220 * KiB);
  plant(join(home, "Documents", "notes.bin"), 150 * KiB);
  plant(join(home, "Documents", "tiny.txt"), 1024);
  plant(join(home, ".Trash", "already-deleted.bin"), 400 * KiB);
  plant(join(home, "project", ".git", "objects", "pack-0001"), 500 * KiB);
  plant(join(home, "Movies", "clip.mov"), 210 * KiB);
  symlinkSync(join(home, "Downloads", "film.mov"), join(home, "Downloads", "film-link.mov"));
  symlinkSync(home, join(home, "Downloads", "home-link"));
  symlinkSync(join(home, "Downloads"), join(home, "downloads-alias"));
  mkdirSync(join(home, ".Trash"), { recursive: true });
  writeFileSync(join(home, ".Trash", "film.mov"), "old");
}
