import { spawnSync } from "node:child_process";
import { lstat, mkdir, readFile, readdir, rename, rm, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { join, relative, resolve, sep } from "node:path";
import type { Reason } from "../../types.ts";
import type { AppInfo, ListAppsOptions, RelatedCategory, RelatedItem, RelatedKind, UninstallOptions, UninstallOutcome, UninstallReport } from "./types.ts";
import { realGuard, refusalCode } from "../paths.ts";
import { diskBytes } from "../space.ts";

export type DeleteHook = { beforeDelete?: () => void | Promise<void> };

export const DEFAULT_APP_DIRS = ["/Applications", "~/Applications"];

export function defaultAppDirs(home: string): string[] {
  return DEFAULT_APP_DIRS.map((dir) => expandHome(dir, home));
}

export function scopedAppDirs(home: string, requested?: readonly string[]): string[] {
  const defaults = defaultAppDirs(home);
  if (!requested) return defaults;
  const scoped: string[] = [];
  for (const dir of requested) {
    const expanded = resolve(expandHome(dir, home));
    if (defaults.some((fallback) => isUnder(expanded, fallback))) scoped.push(expanded);
  }
  return scoped;
}

export function homeAppDirs(home: string): string[] {
  const resolvedHome = resolve(home);
  return defaultAppDirs(home).filter((dir) => isUnder(dir, resolvedHome));
}

const RELATED_TEMPLATES: Array<{
  template: string;
  kind: RelatedKind;
  category: RelatedCategory;
}> = [
  { template: "Library/Application Support/{id}", kind: "app-support", category: "user-data" },
  { template: "Library/Caches/{id}", kind: "caches", category: "cache" },
  { template: "Library/Preferences/{id}.plist", kind: "preferences", category: "config" },
  { template: "Library/Logs/{id}", kind: "logs", category: "diagnostic" },
  { template: "Library/Saved Application State/{id}.savedState", kind: "saved-state", category: "diagnostic" },
  { template: "Library/Containers/{id}", kind: "container", category: "user-data" },
  { template: "Library/Group Containers/{id}", kind: "group-container", category: "integration" },
  { template: "Library/WebKit/{id}", kind: "webkit", category: "cache" },
  { template: "Library/HTTPStorages/{id}", kind: "http-storage", category: "cache" },
  { template: "Library/Application Scripts/{id}", kind: "app-scripts", category: "integration" },
  { template: "Library/LaunchAgents/{id}.plist", kind: "launch-agent", category: "integration" },
  { template: "Library/Cookies/{id}.binarycookies", kind: "cookies", category: "config" },
];

const DENY_PATHS = [
  "/",
  "/System",
  "/usr",
  "/bin",
  "/sbin",
  "/Library",
  "/Applications",
];

export function expandHome(path: string, home: string): string {
  return path.replace(/^~(?=$|[/\\])/, home);
}

function isUnder(path: string, parent: string): boolean {
  const resolvedPath = resolve(path);
  const resolvedParent = resolve(parent);
  return resolvedPath === resolvedParent || resolvedPath.startsWith(resolvedParent + sep);
}

async function exists(path: string): Promise<boolean> {
  try {
    await stat(path);
    return true;
  } catch {
    return false;
  }
}

async function dirSize(path: string): Promise<number> {
  const root = await lstat(path).catch(() => null);
  if (root?.isSymbolicLink()) return diskBytes(root);
  if (root?.isFile()) return diskBytes(root);
  let total = 0;
  const stack = [resolve(path)];
  while (stack.length) {
    const current = stack.pop();
    if (current === undefined) continue;
    try {
      const entries = await readdir(current, { withFileTypes: true });
      for (const entry of entries) {
        const full = join(current, entry.name);
        if (entry.isDirectory()) {
          stack.push(full);
        } else {
          total += diskBytes(await lstat(full));
        }
      }
    } catch {
    }
  }
  return total;
}

function parseInfoPlist(xml: string): { bundleId?: string; name?: string; displayName?: string } {
  const result: { bundleId?: string; name?: string; displayName?: string } = {};
  for (const match of xml.matchAll(/<key>\s*([^<]+?)\s*<\/key>\s*<string>([^<]*)<\/string>/g)) {
    const key = match[1];
    const value = match[2];
    if (key === "CFBundleIdentifier") result.bundleId = value;
    else if (key === "CFBundleName") result.name = value;
    else if (key === "CFBundleDisplayName") result.displayName = value;
  }
  return result;
}

async function readPlistXML(plistPath: string): Promise<string | null> {
  let xml: string;
  try {
    xml = await readFile(plistPath, "utf8");
  } catch {
    return null;
  }
  if (!xml.startsWith("bplist")) return xml;
  if (process.platform !== "darwin") return null;
  const converted = spawnSync("/usr/bin/plutil", ["-convert", "xml1", "-o", "-", plistPath], {
    encoding: "utf8",
  });
  return converted.status === 0 ? converted.stdout : null;
}

async function readBundleInfo(appPath: string): Promise<{ bundleId: string; name: string } | null> {
  const plistPath = join(appPath, "Contents", "Info.plist");
  const xml = await readPlistXML(plistPath);
  if (!xml) return null;
  const parsed = parseInfoPlist(xml);
  if (!parsed.bundleId) return null;
  const name = parsed.displayName ?? parsed.name ?? parsed.bundleId;
  return { bundleId: parsed.bundleId, name };
}

export function isSafeBundleId(bundleId: string): boolean {
  if (bundleId.length === 0 || bundleId === ".") return false;
  if (bundleId.includes("/") || bundleId.includes("\\") || bundleId.includes("..")) return false;
  return !/[\u0000-\u001f\u007f]/.test(bundleId);
}

function deriveRelatedItems(home: string, bundleId: string): RelatedItem[] {
  if (!isSafeBundleId(bundleId)) return [];
  return RELATED_TEMPLATES.map(({ template, kind, category }) => ({
    path: expandHome(join(home, template.replace(/{id}/g, bundleId)), home),
    kind,
    category,
    bytes: null,
  }));
}

export function deriveRelatedPaths(home: string, bundleId: string): string[] {
  return deriveRelatedItems(home, bundleId).map((item) => item.path);
}

async function boundedDirSize(path: string, limit = 20_000): Promise<number | null> {
  const root = await lstat(path).catch(() => null);
  if (!root) return null;
  if (root.isSymbolicLink()) return diskBytes(root);
  if (root.isFile()) return diskBytes(root);
  let total = 0;
  let seen = 0;
  const stack = [resolve(path)];
  while (stack.length) {
    const current = stack.pop();
    if (current === undefined) continue;
    try {
      const entries = await readdir(current, { withFileTypes: true });
      for (const entry of entries) {
        seen += 1;
        if (seen > limit) return null;
        const full = join(current, entry.name);
        if (entry.isDirectory()) {
          stack.push(full);
        } else {
          total += diskBytes(await lstat(full));
        }
      }
    } catch {
    }
  }
  return total;
}

export function isSystemApp(appPath: string): boolean {
  const resolved = resolve(appPath);
  return resolved.startsWith("/System/Applications" + sep) || resolved === "/System/Applications";
}

export function isAllowedAppDir(appPath: string, appDirs: string[], home: string): boolean {
  const resolved = resolve(appPath);
  for (const dir of appDirs) {
    const expanded = expandHome(dir, home);
    if (isUnder(resolved, expanded)) {
      const rel = relative(expanded, resolved);
      return !rel.includes(sep);
    }
  }
  return false;
}

export function isDenied(path: string, home: string): boolean {
  const resolved = resolve(path);
  const resolvedHome = resolve(home);

  const isAllowedAppBundle = (p: string) => {
    const appDirs = ["/Applications", join(home, "Applications")];
    for (const dir of appDirs) {
      const expanded = expandHome(dir, home);
      if (isUnder(p, expanded)) {
        const rel = relative(expanded, p);
        if (!rel.includes(sep) && rel.endsWith(".app")) {
          return true;
        }
      }
    }
    return false;
  };

  if (isAllowedAppBundle(resolved)) {
    return false;
  }

  for (const deny of DENY_PATHS) {
    if (isUnder(resolved, deny)) return true;
  }

  const homeDeny = [
    join(resolvedHome, "Library"),
    join(resolvedHome, "Library", "Application Support"),
    join(resolvedHome, "Library", "Caches"),
    join(resolvedHome, "Library", "Preferences"),
    join(resolvedHome, "Library", "Containers"),
    join(resolvedHome, "Library", "Group Containers"),
    join(resolvedHome, "Library", "Logs"),
  ];

  for (const deny of homeDeny) {
    if (isUnder(resolved, deny)) return true;
  }

  if (!isUnder(resolved, resolvedHome) && !isUnder(resolved, "/Applications") && !isUnder(resolved, join(resolvedHome, "Applications"))) {
    return true;
  }

  return false;
}

async function concurrentMap<T, R>(
  items: readonly T[],
  limit: number,
  run: (item: T) => Promise<R>,
): Promise<Array<R | null>> {
  const results: Array<R | null> = new Array(items.length);
  let next = 0;
  const worker = async () => {
    while (true) {
      const index = next++;
      if (index >= items.length) return;
      try {
        results[index] = await run(items[index]!);
      } catch {
        results[index] = null;
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(limit, Math.max(1, items.length)) }, worker));
  return results;
}

async function measureRelated(home: string, bundleId: string): Promise<RelatedItem[]> {
  const candidates = deriveRelatedItems(home, bundleId);
  const measured = await Promise.all(
    candidates.map(async (item) => {
      const present = await stat(item.path).catch(() => null);
      if (!present) return null;
      const root = await lstat(item.path).catch(() => null);
      if (!root) return null;
      const bytes = root.isFile() || root.isSymbolicLink() ? diskBytes(root) : await boundedDirSize(item.path);
      return { ...item, bytes };
    }),
  );
  return measured.filter((item): item is RelatedItem => item !== null);
}

export async function listApps(opts: ListAppsOptions): Promise<AppInfo[]> {
  const home = opts.home ?? homedir();
  const appDirs = scopedAppDirs(home, opts.appDirs);
  const results: AppInfo[] = [];

  for (const appDir of appDirs) {
    let entries: string[];
    try {
      entries = await readdir(appDir, { withFileTypes: true })
        .then((list) => list.filter((e) => e.isDirectory() && e.name.endsWith(".app")).map((e) => e.name));
    } catch {
      continue;
    }

    const scanned = await concurrentMap(entries, 4, async (name) => {
      const appPath = join(appDir, name);
      const info = await readBundleInfo(appPath);
      if (!info) return null;

      const [bytes, related] = await Promise.all([
        dirSize(appPath),
        measureRelated(home, info.bundleId),
      ]);

      return {
        bundleId: info.bundleId,
        name: info.name,
        path: appPath,
        bytes,
        relatedPaths: related.map((item) => item.path),
        related,
        protected: isSystemApp(appPath) || info.bundleId.startsWith("com.apple."),
      } satisfies AppInfo;
    });
    for (const app of scanned) {
      if (app) results.push(app);
    }
  }

  return results.sort((a, b) => a.name.localeCompare(b.name));
}

async function recheck(src: string, first: string, hook?: () => void | Promise<void>): Promise<Reason | null> {
  await hook?.();
  const again = realGuard(src);
  if ("refused" in again) return { code: refusalCode(again.refused) };
  if (again.real !== first) return { code: "changed" };
  return null;
}

export async function moveToTrash(src: string, trashDir: string, hooks: DeleteHook = {}): Promise<{ status: "trashed" | "failed"; bytes: number; detail: Reason | null }> {
  const source = resolve(src);
  const first = realGuard(source);
  if ("refused" in first) return { status: "failed", bytes: 0, detail: { code: refusalCode(first.refused) } };
  const bytes = await dirSize(source);
  const name = source.split(sep).filter(Boolean).pop() ?? "unknown";
  await mkdir(trashDir, { recursive: true });
  let dest = join(trashDir, name);
  let suffix = 1;
  while (await exists(dest)) {
    dest = join(trashDir, `${name}.${suffix}`);
    suffix++;
  }
  const race = await recheck(source, first.real, hooks.beforeDelete);
  if (race) return { status: "failed", bytes, detail: race };
  try {
    await rename(source, dest);
    return { status: "trashed", bytes, detail: { code: "moved_to_trash", params: { path: dest } } };
  } catch (err) {
    return { status: "failed", bytes, detail: { code: "io_error", params: { code: "EUNKNOWN", message: String(err) } } };
  }
}

export async function purgePath(src: string, hooks: DeleteHook = {}): Promise<{ status: "purged" | "failed"; bytes: number; detail: Reason | null }> {
  const source = resolve(src);
  const first = realGuard(source);
  if ("refused" in first) return { status: "failed", bytes: 0, detail: { code: refusalCode(first.refused) } };
  const bytes = await dirSize(source);
  const race = await recheck(source, first.real, hooks.beforeDelete);
  if (race) return { status: "failed", bytes, detail: race };
  try {
    await rm(source, { recursive: true, force: true });
    return { status: "purged", bytes, detail: { code: "purged" } };
  } catch (err) {
    return { status: "failed", bytes, detail: { code: "io_error", params: { code: "EUNKNOWN", message: String(err) } } };
  }
}

export async function uninstall(opts: UninstallOptions): Promise<UninstallReport> {
  const { home, appPath, relatedPaths, confirm, purge = false, trashDir } = opts;

  if (!confirm) {
    const failedOutcome = (p: string) => ({ path: p, status: "failed" as const, bytes: 0, detail: { code: "confirm_required" as const } });
    return {
      outcomes: [
        failedOutcome(appPath),
        ...relatedPaths.map(failedOutcome),
      ],
      summary: { trashed: 0, purged: 0, skipped: 0, failed: 1 + relatedPaths.length, totalBytes: 0 },
    };
  }

  const resolvedAppPath = resolve(appPath);
  const appDirs = scopedAppDirs(home, opts.appDirs);

  if (!resolvedAppPath.endsWith(".app" + sep) && !resolvedAppPath.endsWith(".app")) {
    return {
      outcomes: [{ path: appPath, status: "failed", bytes: 0, detail: { code: "not_an_app" } }],
      summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
    };
  }

  if (isSystemApp(resolvedAppPath)) {
    return {
      outcomes: [{ path: appPath, status: "failed", bytes: 0, detail: { code: "system_app" } }],
      summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
    };
  }

  if (!isAllowedAppDir(resolvedAppPath, appDirs, home)) {
    return {
      outcomes: [{ path: appPath, status: "failed", bytes: 0, detail: { code: "not_allowed_dir" } }],
      summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
    };
  }

  if (isDenied(resolvedAppPath, home)) {
    return {
      outcomes: [{ path: appPath, status: "failed", bytes: 0, detail: { code: "denied_path" } }],
      summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
    };
  }

  const bundleInfo = await readBundleInfo(resolvedAppPath);
  if (!bundleInfo) {
    return {
      outcomes: [{ path: appPath, status: "failed", bytes: 0, detail: { code: "no_bundle_id" } }],
      summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
    };
  }
  if (!isSafeBundleId(bundleInfo.bundleId)) {
    return {
      outcomes: [
        { path: appPath, status: "failed", bytes: 0, detail: { code: "bad_bundle_id", params: { id: bundleInfo.bundleId } } },
      ],
      summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
    };
  }
  if (bundleInfo.bundleId.startsWith("com.apple.")) {
    return {
      outcomes: [{ path: appPath, status: "failed", bytes: 0, detail: { code: "system_app" } }],
      summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
    };
  }

  const expectedRelatedPaths = new Set(deriveRelatedPaths(home, bundleInfo.bundleId).map((p) => resolve(p)));

  const resolvedRelatedPaths = relatedPaths.map((p) => resolve(p));

  for (const p of resolvedRelatedPaths) {
    if (!isUnder(p, home) || resolve(p) === resolve(home)) {
      return {
        outcomes: [{ path: p, status: "failed", bytes: 0, detail: { code: "leftover_escapes_home" } }],
        summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
      };
    }
    if (!expectedRelatedPaths.has(p)) {
      return {
        outcomes: [{ path: p, status: "failed", bytes: 0, detail: { code: "not_a_leftover" } }],
        summary: { trashed: 0, purged: 0, skipped: 0, failed: 1, totalBytes: 0 },
      };
    }
  }

  const allPaths = [resolvedAppPath, ...resolvedRelatedPaths];
  const trash = trashDir ? expandHome(trashDir, home) : join(home, ".Trash");
  const outcomes: UninstallOutcome[] = [];

  for (const p of allPaths) {
    if (!(await exists(p))) {
      outcomes.push({ path: p, status: "skipped", bytes: 0, detail: { code: "not_found" } });
      continue;
    }

    if (purge) {
      const result = await purgePath(p, { beforeDelete: opts.beforeDelete });
      outcomes.push({ path: p, ...result });
    } else {
      const result = await moveToTrash(p, trash, { beforeDelete: opts.beforeDelete });
      outcomes.push({ path: p, ...result });
    }
  }

  const summary = outcomes.reduce(
    (acc, o) => {
      acc[o.status]++;
      if (o.status === "trashed" || o.status === "purged") acc.totalBytes += o.bytes;
      return acc;
    },
    { trashed: 0, purged: 0, skipped: 0, failed: 0, totalBytes: 0 } as UninstallReport["summary"],
  );

  return { outcomes, summary };
}