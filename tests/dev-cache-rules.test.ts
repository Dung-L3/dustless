import { afterAll, describe, expect, test } from "bun:test";
import { chmod, mkdir, mkdtemp, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Finding, Rule, ScanReport } from "../src/types.ts";
import { SCHEMA_VERSION } from "../src/types.ts";
import { apply } from "../src/core/apply.ts";
import { matchesBasename, patternsVerdict, resolvePattern } from "../src/core/paths.ts";
import { defect, loadRules } from "../src/core/rules.ts";

const sandbox = await mkdtemp(join(tmpdir(), "dustless-dev-cache-"));
const originalXdg = process.env["XDG_CONFIG_HOME"];
process.env["XDG_CONFIG_HOME"] = join(sandbox, "config");

afterAll(async () => {
  if (originalXdg === undefined) delete process.env["XDG_CONFIG_HOME"];
  else process.env["XDG_CONFIG_HOME"] = originalXdg;
  await rm(sandbox, { recursive: true, force: true });
});

type Case = { id: string; tier: "green" | "yellow"; create: string[]; expect: string[]; busy?: string };

const XCODE = "/Applications/Xcode.app/Contents/MacOS/Xcode";

const CASES: Case[] = [
  {
    id: "xcode.derived_data",
    tier: "green",
    create: ["Library/Developer/Xcode/DerivedData/App-abc", "Library/Developer/Xcode/DerivedData/ModuleCache.noindex"],
    expect: ["Library/Developer/Xcode/DerivedData/App-abc", "Library/Developer/Xcode/DerivedData/ModuleCache.noindex"],
    busy: XCODE,
  },
  {
    id: "xcode.coresimulator_caches",
    tier: "green",
    create: ["Library/Developer/CoreSimulator/Caches/dyld"],
    expect: ["Library/Developer/CoreSimulator/Caches/dyld"],
    busy: "/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator",
  },
  {
    id: "cocoapods.cache",
    tier: "green",
    create: ["Library/Caches/CocoaPods/Pods"],
    expect: ["Library/Caches/CocoaPods/Pods"],
    busy: "ruby /opt/homebrew/bin/pod install",
  },
  {
    id: "jetbrains.caches",
    tier: "green",
    create: ["Library/Caches/JetBrains/IntelliJIdea2026.1"],
    expect: ["Library/Caches/JetBrains/IntelliJIdea2026.1"],
    busy: "/Applications/IntelliJ IDEA.app/Contents/MacOS/idea",
  },
  {
    id: "vscode.caches",
    tier: "green",
    create: [
      "Library/Application Support/Code/Cache",
      "Library/Application Support/Code/CachedData",
      "Library/Application Support/Code/CachedExtensionVSIXs",
      "Library/Application Support/Code/Code Cache",
      "Library/Application Support/Code/GPUCache",
      "Library/Application Support/Code/User",
    ],
    expect: [
      "Library/Application Support/Code/Cache",
      "Library/Application Support/Code/CachedData",
      "Library/Application Support/Code/CachedExtensionVSIXs",
      "Library/Application Support/Code/Code Cache",
      "Library/Application Support/Code/GPUCache",
    ],
    busy: "/Applications/Visual Studio Code.app/Contents/MacOS/Electron",
  },
  {
    id: "maven.repository",
    tier: "yellow",
    create: [".m2/repository", ".m2/wrapper"],
    expect: [".m2/repository"],
    busy: "/usr/bin/java -classpath /opt/maven/boot/plexus-classworlds.jar org.codehaus.plexus.classworlds.launcher.Launcher clean",
  },
  {
    id: "xcode.archives",
    tier: "yellow",
    create: ["Library/Developer/Xcode/Archives/2026-01-02"],
    expect: ["Library/Developer/Xcode/Archives/2026-01-02"],
    busy: XCODE,
  },
  {
    id: "xcode.device_support",
    tier: "yellow",
    create: [
      "Library/Developer/Xcode/iOS DeviceSupport/17.5 (21F79)",
      "Library/Developer/Xcode/watchOS DeviceSupport/10.5",
      "Library/Developer/Xcode/tvOS DeviceSupport/17.4",
      "Library/Developer/Xcode/Products/keep",
    ],
    expect: [
      "Library/Developer/Xcode/iOS DeviceSupport/17.5 (21F79)",
      "Library/Developer/Xcode/tvOS DeviceSupport/17.4",
      "Library/Developer/Xcode/watchOS DeviceSupport/10.5",
    ],
    busy: XCODE,
  },
  {
    id: "macos.app_logs",
    tier: "yellow",
    create: ["Library/Logs/Homebrew", "Library/Logs/DiagnosticReports", "Library/Logs/CrashReporter"],
    expect: ["Library/Logs/Homebrew"],
  },
];

const rules = await loadRules();
const byId = (id: string): Rule => {
  const found = rules.find((rule) => rule.id === id);
  expect(found).toBeDefined();
  return found as Rule;
};

const patternsOf = (rule: Rule): string[] => {
  const paths = rule.paths as Record<string, string | string[]>;
  return Object.values(paths).flatMap((value) => (Array.isArray(value) ? value : [value]));
};

const finding = (ruleId: string, tier: "green" | "yellow", path: string): Finding => ({
  ruleId,
  tier,
  desc: "x",
  path,
  bytes: 1024,
  mtime: 0,
  atime: 0,
  ageDays: 999,
  verified: true,
  blocked: false,
  note: [],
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
  unscannableSummary: { absent: 0, no_access: 0, not_supported: 0, error: 0, red: 0 },
});

const fakePs = async (name: string, line: string): Promise<() => void> => {
  const bin = join(sandbox, `bin-${name}`);
  await mkdir(bin, { recursive: true });
  await writeFile(join(bin, "ps"), `#!/bin/sh\necho ${JSON.stringify(line)}\nexit 0\n`);
  await chmod(join(bin, "ps"), 0o755);
  const prior = process.env["PATH"];
  process.env["PATH"] = `${bin}:${prior ?? ""}`;
  return () => {
    if (prior === undefined) delete process.env["PATH"];
    else process.env["PATH"] = prior;
  };
};

const present = async (path: string): Promise<boolean> => await stat(path).then(() => true, () => false);

describe("bundled developer cache rules", () => {
  for (const spec of CASES) {
    test(`${spec.id} is a ${spec.tier} rule that passes the static scope checks`, () => {
      const rule = byId(spec.id);
      expect(rule.tier).toBe(spec.tier);
      expect(defect(rule as unknown as Record<string, unknown>, true)).toBeNull();
      expect(patternsVerdict(patternsOf(rule)).ok).toBe(true);
    });

    test(`${spec.id} resolves only its own directories in a fixture home`, async () => {
      const home = await mkdtemp(join(sandbox, "home-"));
      for (const dir of spec.create) await mkdir(join(home, dir), { recursive: true });
      const rule = byId(spec.id);
      const found: string[] = [];
      for (const pattern of patternsOf(rule)) {
        const out = await resolvePattern(pattern.replace(/^~/, home));
        found.push(...out.paths.filter((path) => matchesBasename(path, rule.match)));
      }
      expect(found.sort()).toEqual(spec.expect.map((dir) => join(home, dir)).sort());
    });
  }

  for (const spec of CASES.filter((item) => item.busy)) {
    // the fake `ps` is a shell script on PATH, which Windows cannot run; core.test.ts skips the same way
    test.skipIf(process.platform === "win32")(`${spec.id} is skipped while its tool is running`, async () => {
      const victim = join(sandbox, `victim-${spec.id}`);
      await mkdir(victim, { recursive: true });
      await writeFile(join(victim, "blob.bin"), "payload");
      const restore = await fakePs(spec.id, spec.busy as string);
      try {
        const result = await apply(report([finding(spec.id, spec.tier, victim)]), {
          assumeYes: true,
          tiers: { [spec.id]: spec.tier },
        });
        expect(result.outcomes[0]?.status).toBe("skipped");
        expect(result.outcomes[0]?.detail?.code).toBe("busy_process");
        expect(await present(join(victim, "blob.bin"))).toBe(true);
      } finally {
        restore();
      }
    });
  }

  test("an unrelated process does not block a developer cache rule", async () => {
    const victim = join(sandbox, "victim-free");
    await mkdir(victim, { recursive: true });
    await writeFile(join(victim, "blob.bin"), "payload");
    const restore = await fakePs("free", "/sbin/launchd");
    try {
      const result = await apply(report([finding("cocoapods.cache", "green", victim)]), {
        assumeYes: true,
        tiers: { "cocoapods.cache": "green" },
      });
      expect(result.outcomes[0]?.status).toBe("deleted");
    } finally {
      restore();
    }
  });
});
