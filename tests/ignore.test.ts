import { afterAll, describe, expect, test } from "bun:test";
import { mkdir, mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { apply } from "../src/core/apply.ts";
import { addIgnore, ignorePath, isIgnored, loadIgnores, normalizeIgnorePath, removeIgnore } from "../src/core/ignore.ts";
import { HOME } from "../src/core/paths.ts";
import { scan } from "../src/core/scan.ts";
import type { Finding, ScanReport } from "../src/types.ts";
import { SCHEMA_VERSION } from "../src/types.ts";

const sandbox = await mkdtemp(join(tmpdir(), "dustless-ignore-"));
const priorConfigHome = process.env["XDG_CONFIG_HOME"];
process.env["XDG_CONFIG_HOME"] = join(sandbox, "config");

const exists = async (path: string): Promise<boolean> => await stat(path).then(() => true, () => false);

const writeConfig = async (name: string, body: string): Promise<void> => {
  await mkdir(join(sandbox, "config", "dustless"), { recursive: true });
  await writeFile(join(sandbox, "config", "dustless", name), body);
};

const plant = async (name: string): Promise<string> => {
  const dir = join(sandbox, name);
  await mkdir(dir, { recursive: true });
  await writeFile(join(dir, "blob.bin"), Buffer.alloc(4096, 1));
  return dir;
};

const finding = (path: string): Finding => ({
  ruleId: "test.cache", tier: "green", desc: "x", path, bytes: 4096, mtime: 0, atime: 0, ageDays: 999, verified: true, blocked: false, note: [],
});

const report = (findings: Finding[]): ScanReport => ({
  schemaVersion: SCHEMA_VERSION,
  findings,
  totals: { green: { count: 0, bytes: 0 }, yellow: { count: 0, bytes: 0 }, red: { count: 0, bytes: 0 }, blocked: { count: 0, bytes: 0 } },
  reclaimable: 0,
  freeBefore: 0,
  platform: "mac",
  scannedMs: 0,
  unscannable: [],
  unscannableSummary: { absent: 0, no_access: 0, not_supported: 0, error: 0, red: 0, protected: 0 },
});

afterAll(async () => {
  if (priorConfigHome === undefined) delete process.env["XDG_CONFIG_HOME"];
  else process.env["XDG_CONFIG_HOME"] = priorConfigHome;
  await rm(sandbox, { recursive: true, force: true });
});

describe("ignore paths", () => {
  test("normalizing expands ~, makes the path absolute and drops the trailing slash", () => {
    expect(normalizeIgnorePath("~/proj/cache/")).toBe(join(HOME, "proj", "cache"));
    expect(normalizeIgnorePath(" ~/a/../b ")).toBe(join(HOME, "b"));
  });

  test("an entry covers its own path and everything below it, for its own rule only", () => {
    const entries = [{ ruleId: "r.one", path: "/h/proj/node_modules" }];
    expect(isIgnored(entries, "r.one", "/h/proj/node_modules")).toBe(true);
    expect(isIgnored(entries, "r.one", "/h/proj/node_modules/.cache")).toBe(true);
    expect(isIgnored(entries, "r.one", "/h/proj/node_modules2")).toBe(false);
    expect(isIgnored(entries, "r.one", "/h/proj")).toBe(false);
    expect(isIgnored(entries, "r.two", "/h/proj/node_modules")).toBe(false);
  });
});

describe("the ignore file", () => {
  test("a missing file is an empty list and a malformed one is an error that names the file", async () => {
    expect(await loadIgnores()).toEqual([]);
    for (const body of ["not json", "{}", `[{"ruleId":"a"}]`, `[{"ruleId":"","path":"/x"}]`]) {
      await writeConfig("ignore.json", body);
      await expect(loadIgnores()).rejects.toThrow("ignore.json");
    }
    await rm(ignorePath());
  });

  test("add validates the rule and the path, is idempotent and keeps the file sorted", async () => {
    const inside = join(HOME, "dustless-ignore-test", "cache");
    await expect(addIgnore("no.such.rule", inside)).rejects.toThrow('không có rule "no.such.rule"');
    await expect(addIgnore("npm.cacache", join(sandbox, "elsewhere"))).rejects.toThrow("$HOME");
    await expect(addIgnore("npm.cacache", HOME)).rejects.toThrow("$HOME");
    await expect(addIgnore("npm.cacache", join(HOME, "Documents", "x"))).rejects.toThrow("danh sách đỏ");
    expect(await exists(ignorePath())).toBe(false);

    expect((await addIgnore("npm.cacache", inside)).changed).toBe(true);
    expect((await addIgnore("npm.cacache", `${inside}/`)).changed).toBe(false);
    await addIgnore("gradle.version_cache", inside);
    expect(JSON.parse(await readFile(ignorePath(), "utf8"))).toEqual([
      { ruleId: "gradle.version_cache", path: inside },
      { ruleId: "npm.cacache", path: inside },
    ]);

    expect((await removeIgnore("npm.cacache", inside)).changed).toBe(true);
    expect((await removeIgnore("npm.cacache", inside)).changed).toBe(false);
    expect((await removeIgnore("gradle.version_cache", inside)).changed).toBe(true);
    expect(await loadIgnores()).toEqual([]);
  });
});

describe("scan and apply honour the list", () => {
  test("scan drops ignored findings and reports how many", async () => {
    const kept = await plant("kept");
    const skipped = await plant("skipped");
    await writeConfig("rules.yaml", `- id: test.cache\n  tier: green\n  desc: cache\n  recoveryLabel: download\n  paths: { all: [${JSON.stringify(kept)}, ${JSON.stringify(skipped)}] }\n`);
    await writeConfig("ignore.json", JSON.stringify([{ ruleId: "test.cache", path: skipped }]));
    const result = await scan({ roots: [sandbox] });
    expect(result.findings.filter((f) => f.ruleId === "test.cache").map((f) => f.path)).toEqual([kept]);
    expect(result.ignoredCount).toBe(1);
    await writeConfig("ignore.json", "[]");
    const open = await scan({ roots: [sandbox] });
    expect(open.findings.filter((f) => f.ruleId === "test.cache")).toHaveLength(2);
    expect(open.ignoredCount).toBe(0);
  });

  test("apply skips an ignored finding it is handed explicitly and leaves the payload", async () => {
    const dir = await plant("handed");
    await writeConfig("rules.yaml", `- id: test.cache\n  tier: green\n  desc: cache\n  recoveryLabel: download\n  paths: { all: ${JSON.stringify(dir)} }\n`);
    await writeConfig("ignore.json", JSON.stringify([{ ruleId: "test.cache", path: sandbox }]));
    const result = await apply(report([finding(dir)]), { assumeYes: true, tiers: { "test.cache": "green" }, only: new Set([dir]) });
    expect(result.outcomes[0]?.status).toBe("skipped");
    expect(result.outcomes[0]?.detail?.code).toBe("ignored");
    expect(result.deletedBytes).toBe(0);
    expect(await exists(join(dir, "blob.bin"))).toBe(true);
  });
});
