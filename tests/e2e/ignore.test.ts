import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { mkdir, readFile, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BINARY, applyJson, plant, sandbox, scanJson, userRules, type Sandbox } from "./harness.ts";

const exists = async (path: string): Promise<boolean> => await stat(path).then(() => true, () => false);

const RULE =
  `- id: test.cache\n  tier: green\n  desc: cache de thu\n  recoveryLabel: download\n  paths: { all: ["~/proj/a/cache", "~/proj/b/cache"] }\n`;

describe("the ignore list", () => {
  let box: Sandbox;
  let a: string;
  let b: string;
  const file = (): string => join(box.home, ".config", "dustless", "ignore.json");
  const findingPaths = async (): Promise<{ paths: string[]; ignored: number | undefined }> => {
    const run = await box.run(["scan", "--json"]);
    const report = scanJson(run.stdout);
    return { paths: report.findings.filter((f) => f.ruleId === "test.cache").map((f) => f.path).sort(), ignored: report.ignoredCount };
  };

  beforeAll(async () => {
    box = await sandbox("ignore");
    a = join(box.home, "proj", "a", "cache");
    b = join(box.home, "proj", "b", "cache");
    await plant(a, 4096, 2);
    await plant(b, 4096, 2);
    await userRules(box.home, RULE);
  });

  afterAll(async () => {
    await box.dispose();
  });

  test("a fresh scan reports both findings and zero ignored", async () => {
    expect(await findingPaths()).toEqual({ paths: [a, b], ignored: 0 });
  });

  test("add normalizes the path, stores it once and is idempotent", async () => {
    const first = JSON.parse((await box.run(["ignore", "add", "test.cache", "~/proj/a/cache/", "--json"])).stdout);
    expect(first).toEqual({ schemaVersion: 2, changed: true, entry: { ruleId: "test.cache", path: a } });
    const again = JSON.parse((await box.run(["ignore", "add", "test.cache", a, "--json"])).stdout);
    expect(again.changed).toBe(false);
    expect(JSON.parse(await readFile(file(), "utf8"))).toEqual([{ ruleId: "test.cache", path: a }]);
  });

  test("scan drops the ignored finding and counts it", async () => {
    expect(await findingPaths()).toEqual({ paths: [b], ignored: 1 });
    const human = (await box.run(["scan"])).stdout;
    expect(human).toContain("1 mục bị bỏ qua");
  });

  test("apply never deletes an ignored item, even when it is named in --only-file", async () => {
    const selection = join(box.home, "selection.json");
    await writeFile(selection, JSON.stringify([a, b]));
    const run = await box.run(["apply", "--yes", "--json", "--only-file", selection]);
    const report = applyJson(run.stdout);
    expect(report.outcomes.some((o) => o.path === a && o.status === "deleted")).toBe(false);
    expect(await exists(a)).toBe(true);
    expect(await exists(b)).toBe(false);
    await plant(b, 4096, 2);
  });

  test("an ignored parent path hides every finding below it for that rule", async () => {
    await box.run(["ignore", "add", "test.cache", "~/proj"]);
    expect(await findingPaths()).toEqual({ paths: [], ignored: 2 });
  });

  test("list shows the rule description and path, human and json", async () => {
    const listed = JSON.parse((await box.run(["ignore", "list", "--json"])).stdout);
    expect(listed.schemaVersion).toBe(2);
    expect(listed.entries).toEqual([
      { ruleId: "test.cache", path: join(box.home, "proj"), desc: "cache de thu" },
      { ruleId: "test.cache", path: a, desc: "cache de thu" },
    ]);
    const human = (await box.run(["ignore", "list"])).stdout;
    expect(human).toContain(a);
    expect(human).toContain("2 mục");
  });

  test("add refuses an unknown rule, a path outside HOME and a red-listed path, and changes nothing", async () => {
    const before = await readFile(file());
    const unknown = await box.run(["ignore", "add", "no.such.rule", "~/proj/a/cache", "--json"]);
    expect(unknown.code).toBe(1);
    expect(JSON.parse(unknown.stdout).error).toContain("no.such.rule");
    const outside = await box.run(["ignore", "add", "test.cache", "../zzz"], { cwd: box.home });
    expect(outside.code).toBe(1);
    expect(outside.stderr).toContain("$HOME");
    const home = await box.run(["ignore", "add", "test.cache", "~"]);
    expect(home.code).toBe(1);
    const red = await box.run(["ignore", "add", "test.cache", "~/Documents/x"]);
    expect(red.code).toBe(1);
    expect(red.stderr).toContain("danh sách đỏ");
    const usage = await box.run(["ignore", "add", "test.cache"]);
    expect(usage.code).toBe(1);
    expect(await readFile(file())).toEqual(before);
  });

  test("a corrupt ignore file stops scan and apply instead of silently ignoring the list", async () => {
    const good = await readFile(file());
    await writeFile(file(), "not json");
    const scanned = await box.run(["scan", "--json"]);
    expect(scanned.code).toBe(1);
    expect(JSON.parse(scanned.stdout).error).toContain("ignore.json");
    const applied = await box.run(["apply", "--yes", "--json"]);
    expect(applied.code).toBe(1);
    expect(await exists(a)).toBe(true);
    expect(await exists(b)).toBe(true);
    await writeFile(file(), good);
  });

  test("remove is idempotent and brings the findings back", async () => {
    const first = JSON.parse((await box.run(["ignore", "remove", "test.cache", "~/proj", "--json"])).stdout);
    expect(first.changed).toBe(true);
    expect(JSON.parse((await box.run(["ignore", "remove", "test.cache", "~/proj", "--json"])).stdout).changed).toBe(false);
    expect(await findingPaths()).toEqual({ paths: [b], ignored: 1 });
    await box.run(["ignore", "remove", "test.cache", a]);
    expect(await findingPaths()).toEqual({ paths: [a, b], ignored: 0 });
    expect((await box.run(["ignore", "list"])).stdout).toContain("Danh sách bỏ qua trống.");
  });
});

describe("the ignore list reaches the MCP server", () => {
  let box: Sandbox;
  let cache: string;

  const call = (id: number, name: string, args: unknown): string =>
    JSON.stringify({ jsonrpc: "2.0", id, method: "tools/call", params: { name, arguments: args } });

  const serve = (lines: string[]): Array<{ id: number; result: { isError?: boolean; content: Array<{ text: string }>; structuredContent?: Record<string, unknown> } }> => {
    const out = spawnSync(BINARY, ["mcp"], {
      input: `${lines.join("\n")}\n`,
      encoding: "utf8",
      cwd: "/",
      env: {
        PATH: "/usr/bin:/bin:/usr/sbin:/sbin",
        HOME: box.home,
        USERPROFILE: box.home,
        XDG_CONFIG_HOME: join(box.home, ".config"),
        NO_COLOR: "1",
        TMPDIR: tmpdir(),
      },
    });
    return out.stdout.split("\n").filter(Boolean).map((line) => JSON.parse(line));
  };

  beforeAll(async () => {
    box = await sandbox("ignore-mcp");
    cache = join(box.home, ".npm", "_cacache");
    await mkdir(join(box.home, ".config", "dustless"), { recursive: true });
    await plant(cache, 4096, 2);
    expect((await box.run(["ignore", "add", "npm.cacache", "~/.npm/_cacache"])).code).toBe(0);
  });

  afterAll(async () => {
    await box.dispose();
  });

  test("scan omits the ignored item and apply cannot delete it", async () => {
    const [scanned, applied] = serve([call(1, "scan", {}), call(2, "apply", { rule_ids: ["npm.cacache"], confirm: true })]);
    expect(scanned?.result.structuredContent?.["findings_total"]).toBe(0);
    expect(scanned?.result.content[0]?.text).not.toContain(cache);
    expect(applied?.result.isError).toBe(true);
    expect(await exists(cache)).toBe(true);
  });
});
