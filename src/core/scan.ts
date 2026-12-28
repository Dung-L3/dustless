import { existsSync } from "node:fs";
import { lstat, readdir } from "node:fs/promises";
import { basename, dirname, join, resolve, sep } from "node:path";
import type { Finding, Reason, Rule, ScanReport, Tier, TierStat, UnscannableReason, UnscannableRule } from "../types.ts";
import { SCHEMA_VERSION } from "../types.ts";
import { isProtectedPath, isRedReal, matchesBasename, pathsForRule, patternsVerdict, platform, resolvePattern } from "./paths.ts";
import { loadRules } from "./rules.ts";
import { verify } from "./verify/index.ts";
import { diskBytes, freeSpace } from "./space.ts";

const WALKS = 8;
const DAY = 86_400_000;

type Candidate = { rule: Rule; path: string };
type Tree = { bytes: number; mtime: number; atime: number };

// files of the build systems whose output folder is `build`; a `build` folder without one next to it is
// source (GN, Bazel, a tool's own code), not output, and is never offered (DECISIONS 216)
const BUILD_MARKERS = ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts", "pubspec.yaml", "package.json", "CMakeLists.txt", "pyproject.toml", "setup.py"];

export function isBuildOutput(path: string): boolean {
  if (basename(path) !== "build") return true;
  return BUILD_MARKERS.some((marker) => existsSync(join(dirname(path), marker)));
}

function reasonFromCode(code: string): UnscannableReason {
  if (code === "ENOENT") return "absent";
  if (code === "EACCES" || code === "EPERM") return "no_access";
  return "error";
}

export function withinRoots(path: string, roots: string[]): boolean {
  return roots.some((root) => path === root || path.startsWith(root.endsWith(sep) ? root : root + sep));
}

export async function scan(opts: { roots?: string[]; minBytes?: number } = {}): Promise<ScanReport> {
  const started = Date.now();
  const freeBefore = await freeSpace(opts.roots?.[0]);
  const found: Finding[] = [];
  const unscannableMap = new Map<string, { rule: Rule; reasons: Map<UnscannableReason, Set<string>>; hasScannablePath: boolean }>();
  await pool(await candidates(await loadRules(), opts.roots, unscannableMap), WALKS, async ({ rule, path }) => {
    const finding = await inspect(rule, path);
    if (finding && finding.bytes >= (opts.minBytes ?? 0)) found.push(finding);
  });
  // equal sizes are common once bytes are whole blocks; order them by path so the report is deterministic
  found.sort((a, b) => b.bytes - a.bytes || (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
  const totals = tally(found);
  const unscannable: UnscannableRule[] = [];
  for (const [ruleId, data] of unscannableMap) {
    if (data.hasScannablePath) continue;
    const allReasons = [...data.reasons.entries()].sort(([a], [b]) => a.localeCompare(b));
    // a real failure outranks "absent": a rule with one missing and one failing pattern reports the failure
    const primaryReason = (allReasons.find(([reason]) => reason !== "absent") ?? allReasons[0])?.[0] ?? "error";
    const allPatterns = new Set<string>();
    for (const patterns of data.reasons.values()) for (const p of patterns) allPatterns.add(p);
    unscannable.push({
      ruleId,
      tier: data.rule.tier,
      desc: data.rule.desc,
      reason: primaryReason,
      pathPatterns: [...allPatterns].sort(),
    });
  }
  unscannable.sort((a, b) => a.ruleId.localeCompare(b.ruleId));
  const unscannableSummary: Record<UnscannableReason, number> = { absent: 0, no_access: 0, not_supported: 0, error: 0, red: 0, protected: 0 };
  for (const u of unscannable) unscannableSummary[u.reason] += 1;
  return {
    schemaVersion: SCHEMA_VERSION,
    findings: found,
    totals,
    reclaimable: totals.green.bytes + totals.yellow.bytes,
    freeBefore,
    platform,
    scannedMs: Date.now() - started,
    unscannable,
    unscannableSummary,
  };
}

async function candidates(rules: Rule[], roots?: string[], unscannableMap?: Map<string, { rule: Rule; reasons: Map<UnscannableReason, Set<string>>; hasScannablePath: boolean }>): Promise<Candidate[]> {
  const prefixes = roots?.map((root) => resolve(root));
  const seen = new Set<string>();
  const out: Candidate[] = [];
  for (const rule of rules) {
    const patterns = pathsForRule(rule);
    if (!patterns.length) {
      unscannableMap?.set(rule.id, { rule, reasons: new Map([[ "not_supported", new Set(patterns) ]]), hasScannablePath: false });
      continue;
    }
    const verdict = patternsVerdict(patterns);
    if (!verdict.ok) {
      const reason: UnscannableReason = verdict.kind === "protected" ? "protected" : "not_supported";
      unscannableMap?.set(rule.id, { rule, reasons: new Map([[reason, new Set(patterns)]]), hasScannablePath: false });
      continue;
    }
    const results = await Promise.all(patterns.map((pattern) => resolvePattern(pattern)));
    let hasAnyPath = false;
    const protectedPaths = new Set<string>();
    const ruleData = unscannableMap?.get(rule.id) ?? { rule, reasons: new Map<UnscannableReason, Set<string>>(), hasScannablePath: false };
    for (const [index, result] of results.entries()) {
      if (result.error) {
        const reason = reasonFromCode(result.error.code);
        const set = ruleData.reasons.get(reason) ?? new Set();
        set.add(result.error.pattern);
        ruleData.reasons.set(reason, set);
      } else if (result.paths.length > 0) {
        for (const path of result.paths) {
          if (isRedReal(path)) {
            const set = ruleData.reasons.get("red") ?? new Set();
            set.add(path);
            ruleData.reasons.set("red", set);
            continue;
          }
          if (isProtectedPath(path)) {
            const set = ruleData.reasons.get("protected") ?? new Set();
            set.add(path);
            ruleData.reasons.set("protected", set);
            protectedPaths.add(path);
            continue;
          }
          hasAnyPath = true;
          ruleData.hasScannablePath = true;
        }
      } else {
        // the pattern resolved but matched nothing (an empty cache folder): nothing to scan, not an error
        const set = ruleData.reasons.get("absent") ?? new Set();
        set.add(patterns[index] as string);
        ruleData.reasons.set("absent", set);
      }
    }
    unscannableMap?.set(rule.id, ruleData);
    if (!hasAnyPath) continue;
    const hits = results.flatMap((r) => r.paths);
    for (const path of hits) {
      if (seen.has(path) || isRedReal(path)) continue;
      if (protectedPaths.has(path)) continue;
      if (!matchesBasename(path, rule.match) || !isBuildOutput(path)) continue;
      if (prefixes && !withinRoots(path, prefixes)) continue;
      seen.add(path);
      out.push({ rule, path });
    }
  }
  return out;
}

async function pool(items: Candidate[], limit: number, work: (item: Candidate) => Promise<void>) {
  let cursor = 0;
  await Promise.all(
    Array.from({ length: Math.min(limit, items.length) }, async () => {
      while (cursor < items.length) {
        const item = items[cursor++];
        if (item) await work(item);
      }
    }),
  );
}

async function inspect(rule: Rule, path: string): Promise<Finding | null> {
  const tree = await walk(path);
  if (tree.bytes === 0) return null;
  const ageDays = Math.max(0, (Date.now() - tree.mtime) / DAY);
  const notes: Reason[] = [];
  let tier: Tier = rule.tier;
  let verified = true;
  let blocked = false;
  if (rule.minAgeDays !== undefined && ageDays < rule.minAgeDays) {
    tier = "yellow";
    notes.push({
      code: "min_age",
      params: { age: ageDays.toFixed(1), min: String(rule.minAgeDays) },
    });
  }
  if (rule.requireVerify) {
    const verdict = await verify(rule, path);
    verified = verdict.ok;
    if (!verdict.ok) {
      tier = "yellow";
      blocked = true;
      notes.push({ code: "verify_failed", params: { cause: verdict.cause ?? "unknown", ...(verdict.params ?? {}) } });
    }
  }
  return {
    ruleId: rule.id,
    tier,
    desc: rule.desc,
    path,
    bytes: tree.bytes,
    mtime: tree.mtime,
    atime: tree.atime,
    ageDays,
    verified,
    blocked,
    note: notes,
  };
}

async function walk(root: string): Promise<Tree> {
  const rootMeta = await lstat(root).catch(() => null);
  if (!rootMeta) return { bytes: 0, mtime: 0, atime: 0 };
  const tree: Tree = { bytes: 0, mtime: rootMeta.mtimeMs, atime: rootMeta.atimeMs };
  if (rootMeta.isSymbolicLink()) return { bytes: diskBytes(rootMeta), mtime: rootMeta.mtimeMs, atime: rootMeta.atimeMs };
  if (rootMeta.isFile()) {
    tree.bytes = diskBytes(rootMeta);
    return tree;
  }
  const traced = new Set<string>();
  const stack = [root];
  while (stack.length) {
    const dir = stack.pop();
    if (!dir) break;
    const entries = await readdir(dir, { withFileTypes: true }).catch(() => null);
    if (!entries) continue;
    const files: string[] = [];
    for (const entry of entries) {
      const full = join(dir, entry.name);
      if (entry.isDirectory()) stack.push(full);
      else if (entry.isFile()) files.push(full);
    }
    const stats = await Promise.all(files.map((file) => lstat(file).catch(() => null)));
    for (const meta of stats) {
      if (!meta) continue;
      if (meta.nlink > 1) {
        const identity = `${meta.dev}:${meta.ino}`;
        if (traced.has(identity)) continue;
        traced.add(identity);
      }
      tree.bytes += diskBytes(meta);
      if (meta.mtimeMs > tree.mtime) tree.mtime = meta.mtimeMs;
      if (meta.atimeMs > tree.atime) tree.atime = meta.atimeMs;
    }
  }
  return tree;
}

function tally(findings: Finding[]): Record<Tier, TierStat> {
  const totals: Record<Tier, TierStat> = {
    green: { count: 0, bytes: 0 },
    yellow: { count: 0, bytes: 0 },
    red: { count: 0, bytes: 0 },
    blocked: { count: 0, bytes: 0 },
  };
  for (const finding of findings) {
    if (finding.blocked) {
      totals.blocked.count += 1;
      totals.blocked.bytes += finding.bytes;
      continue;
    }
    const bucket = totals[finding.tier];
    bucket.count += 1;
    bucket.bytes += finding.bytes;
  }
  return totals;
}