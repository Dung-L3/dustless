import { execFileSync, spawnSync } from "node:child_process";
import {
  existsSync,
  linkSync,
  lutimesSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { buildApps, buildCollision, buildLarge, buildRetry } from "./parity-storage.ts";

const REPO = resolve(import.meta.dir, "..");
const RUST = join(import.meta.dir, "target", "release", "dustless");
const DAY = 86_400;
const BASE = Math.floor(Date.now() / 1000);
const VOLATILE = new Set(["scannedMs", "freeBefore", "freeAfter", "freed", "elapsedMs", "scanned_ms", "free_before", "free_after", "elapsed_ms", "free"]);

type Run = { code: number; stdout: string; stderr: string };
type Engine = "bun" | "rust";

function write(path: string, size: number, fill = "x"): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, fill.repeat(size));
}

function git(dir: string, ...args: string[]): void {
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], {
    cwd: dir,
    stdio: "ignore",
    env: { ...process.env, GIT_AUTHOR_DATE: "2020-01-01T00:00:00Z", GIT_COMMITTER_DATE: "2020-01-01T00:00:00Z" },
  });
}

function repo(dir: string, dirty: boolean): void {
  write(join(dir, ".gitignore"), 0);
  writeFileSync(join(dir, ".gitignore"), "node_modules/\nbuild/\n");
  write(join(dir, "src", "main.js"), 20);
  git(dir, "init", "-q");
  git(dir, "add", ".");
  git(dir, "commit", "-q", "-m", "init");
  if (dirty) write(join(dir, "scratch.txt"), 5);
}

function stamp(path: string, days: number): void {
  const when = BASE - Math.round(days * DAY);
  const meta = lstatSync(path);
  if (meta.isDirectory()) {
    for (const name of readdirSync(path)) {
      if (name === ".git") continue;
      stamp(join(path, name), days);
    }
  }
  if (!meta.isSymbolicLink()) utimesSync(path, when, when);
}

function settle(path: string): void {
  const meta = lstatSync(path);
  if (meta.isDirectory()) for (const name of readdirSync(path)) settle(join(path, name));
  if (meta.mtimeMs / 1000 < BASE) return;
  if (meta.isSymbolicLink()) lutimesSync(path, BASE - 21_600, BASE - 21_600);
  else utimesSync(path, BASE - 21_600, BASE - 21_600);
}

function build(home: string, withRules: boolean): void {
  buildTree(home, withRules);
  settle(home);
}

function buildTree(home: string, withRules: boolean): void {
  write(join(home, ".gradle/caches/8.5/a.bin"), 100_000);
  write(join(home, ".gradle/caches/7.6/a.bin"), 50_000);
  write(join(home, ".gradle/caches/9.0/a.bin"), 30_000);
  write(join(home, ".gradle/caches/modules-2/a.bin"), 7_000);
  stamp(join(home, ".gradle/caches"), 60);
  stamp(join(home, ".gradle/caches/9.0"), 1);
  write(join(home, "proj-gradle/settings.gradle"), 0);
  write(join(home, "proj-gradle/gradle/wrapper/gradle-wrapper.properties"), 0);
  writeFileSync(
    join(home, "proj-gradle/gradle/wrapper/gradle-wrapper.properties"),
    "distributionUrl=https\\://services.gradle.org/distributions/gradle-7.6-bin.zip\n",
  );
  write(join(home, ".gradle/wrapper/dists/gradle-8.5-bin/x.zip"), 40_000);
  stamp(join(home, ".gradle/wrapper"), 20);
  write(join(home, ".npm/_cacache/content/one.bin"), 8_000);
  linkSync(join(home, ".npm/_cacache/content/one.bin"), join(home, ".npm/_cacache/content/two.bin"));
  write(join(home, ".npm/_cacache/index/e.json"), 1_000);
  stamp(join(home, ".npm/_cacache"), 50);
  write(join(home, ".npm/_npx/abc/p.js"), 3_000);
  stamp(join(home, ".npm/_npx"), 50);
  write(join(home, ".cache/uv/wheel.whl"), 12_000);
  stamp(join(home, ".cache/uv"), 3);
  write(join(home, "pipreal/w.whl"), 9_000);
  mkdirSync(join(home, ".cache"), { recursive: true });
  symlinkSync(join(home, "pipreal"), join(home, ".cache/pip"));
  write(join(home, ".cache/yarn/v6/a"), 2_000);
  write(join(home, ".cache/yarn/v6/deep/b"), 4_000);
  stamp(join(home, ".cache/yarn"), 10);
  write(join(home, ".bun/install/cache/pkg/a.tgz"), 3_000_000);
  stamp(join(home, ".bun/install/cache"), 7);
  write(join(home, "Library/Caches/com.brave.Browser/Cache/f"), 5_000);
  write(join(home, "Library/Caches/com.brave.Browser/Code Cache/f"), 6_000);
  write(join(home, "Library/Caches/com.brave.Browser/Profile/f"), 7_000);
  write(join(home, "Library/Caches/Homebrew/h.tar"), 11_000);
  write(join(home, "Library/Caches/Google/Chrome/c"), 13_000);
  stamp(join(home, "Library/Caches"), 5);
  write(join(home, ".android/avd/a.avd/disk.img"), 90_000);
  write(join(home, ".android/avd/b.avd/disk.img"), 80_000);
  stamp(join(home, ".android/avd/a.avd"), 45);
  stamp(join(home, ".android/avd/b.avd"), 2);
  write(join(home, ".cargo/registry/cache/empty/.keep"), 0);
  write(join(home, "work/app1/node_modules/dep/index.js"), 30_000);
  write(join(home, "work/app1/build/out.bin"), 21_000);
  write(join(home, "work/app1/package.json"), 10);
  repo(join(home, "work/app1"), false);
  stamp(join(home, "work/app1/node_modules"), 60);
  stamp(join(home, "work/app1/build"), 60);
  write(join(home, "work/app2/node_modules/dep/index.js"), 25_000);
  write(join(home, "work/app2/package.json"), 10);
  repo(join(home, "work/app2"), true);
  stamp(join(home, "work/app2/node_modules"), 60);
  write(join(home, "work/app3/node_modules/.package-lock.json"), 5);
  write(join(home, "work/app3/node_modules/dep/index.js"), 15_000);
  write(join(home, "work/app3/package.json"), 10);
  stamp(join(home, "work/app3/node_modules"), 60);
  stamp(join(home, "work/app3/package.json"), 1);
  write(join(home, "work/app4/node_modules/dep/index.js"), 9_000);
  stamp(join(home, "work/app4/node_modules"), 60);
  write(join(home, "work/app5/node_modules/dep/index.js"), 4_000);
  write(join(home, "work/app5/package.json"), 10);
  stamp(join(home, "work/app5/node_modules"), 3);
  write(join(home, "Desktop/skip/node_modules/dep/index.js"), 4_000);
  write(join(home, "Downloads/skip/node_modules/dep/index.js"), 4_000);
  write(join(home, "Documents/keep/important.txt"), 1_000);
  write(join(home, "nest/outer/inner/f"), 500);
  write(join(home, "nest/outer/side"), 7);
  if (!withRules) return;
  write(join(home, "custom/stale/f"), 100);
  stamp(join(home, "custom/stale"), 2);
  write(join(home, "custom/busy/f"), 200);
  write(join(home, "custom/ok/f"), 300);
  write(join(home, "custom/ok2/a/f"), 400);
  write(join(home, "custom/ok2/b/f"), 500);
  write(join(home, "custom/gitrepo/data/f"), 600);
  write(join(home, "custom/gitrepo/.gitignore"), 0);
  writeFileSync(join(home, "custom/gitrepo/.gitignore"), "data/\n");
  write(join(home, "custom/gitrepo/tracked"), 5);
  git(join(home, "custom/gitrepo"), "init", "-q");
  git(join(home, "custom/gitrepo"), "add", ".");
  git(join(home, "custom/gitrepo"), "commit", "-q", "-m", "x");
  write(join(home, "custom/gitrepo/untracked"), 5);
  write(join(home, "nest/outer/inner/f"), 500);
  const rules = [
    "- id: evil.broad\n  tier: green\n  desc: broad\n  recoveryLabel: download\n  paths: { all: \"~/*\" }",
    "- id: custom.stale\n  tier: yellow\n  desc: stale\n  recoveryLabel: rebuild\n  staleDays: 99999\n  paths: { all: \"~/custom/stale\" }",
    "- id: custom.busy\n  tier: green\n  desc: busy\n  busyProcesses: [\"no-such-process-xyz\"]\n  paths: { all: \"~/custom/busy\" }",
    "- id: custom.ok\n  tier: green\n  desc: ok\n  paths: { all: [\"~/custom/ok\", \"~/custom/ok2/*\"] }",
    "- id: custom.git\n  tier: green\n  desc: git\n  gitClean: true\n  paths: { all: \"~/custom/gitrepo/data\" }",
    "- id: custom.sys\n  tier: green\n  desc: sys\n  paths: { all: \"/Library/Caches/dustless-none\" }",
    "- id: custom.deep\n  tier: green\n  desc: deep\n  paths: { all: \"~/a/**/b\" }",
    "- id: custom.nested_parent\n  tier: green\n  desc: parent\n  paths: { all: \"~/nest/outer\" }",
    "- id: custom.nested_child\n  tier: green\n  desc: child\n  paths: { all: \"~/nest/outer/inner\" }",
    "- id: npm.npx\n  tier: yellow\n  desc: override\n  recoveryLabel: download\n  paths: { all: \"~/.npm/_npx\" }",
  ];
  mkdirSync(join(home, ".config/dustless"), { recursive: true });
  writeFileSync(join(home, ".config/dustless/rules.yaml"), `${rules.join("\n\n")}\n`);
}

function exec(engine: Engine, home: string, args: string[], extraEnv: Record<string, string> = {}, input?: string): Run {
  const env = { ...process.env, HOME: home, NO_COLOR: "1", BUN_RUNTIME_TRANSPILER_CACHE_PATH: "0", ...extraEnv };
  delete (env as Record<string, string | undefined>)["XDG_CONFIG_HOME"];
  const cmd = engine === "bun" ? ["bun", [join(REPO, "src/cli.ts"), ...args]] : [RUST, args];
  const out = spawnSync(cmd[0] as string, cmd[1] as string[], { cwd: REPO, env, encoding: "utf8", timeout: 120_000, input });
  return { code: out.status ?? -1, stdout: out.stdout ?? "", stderr: out.stderr ?? "" };
}

function strip(value: unknown, home: string): unknown {
  if (Array.isArray(value)) return value.map((entry) => strip(entry, home));
  if (typeof value === "string") return value.split(home).join("<HOME>");
  if (value && typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(value).sort()) {
      if (VOLATILE.has(key)) continue;
      out[key] = strip((value as Record<string, unknown>)[key], home);
    }
    return out;
  }
  return value;
}

function normalize(run: Run, home: string): unknown {
  let body: unknown;
  try {
    body = JSON.parse(run.stdout);
  } catch {
    body = run.stdout
      .split(home)
      .join("<HOME>")
      .replace(/— \d+ms — còn trống [^\n]*/g, "— <ms> — <free>")
      .replace(/Dung lượng trống của volume tăng [^\n]*/g, "<freed>")
      .replace(/quét trong \d+ms/g, "quét trong <ms>");
  }
  const cleaned = strip(body, home) as Record<string, unknown>;
  for (const key of ["findings", "outcomes"]) {
    const list = cleaned?.[key];
    if (Array.isArray(list)) {
      list.sort((a, b) => String(a.path).localeCompare(String(b.path)) || String(a.ruleId).localeCompare(String(b.ruleId)));
      for (const entry of list) if (typeof entry.ageDays === "number") entry.ageDays = Math.round(entry.ageDays * 100) / 100;
    }
  }
  return { code: run.code, body: cleaned, stderr: run.stderr.split(home).join("<HOME>") };
}

function tree(dir: string, root = dir): string[] {
  const out: string[] = [];
  for (const name of readdirSync(dir).sort()) {
    const full = join(dir, name);
    const meta = lstatSync(full);
    const rel = full.slice(root.length);
    if (meta.isDirectory()) {
      out.push(`${rel}/`);
      out.push(...tree(full, root));
    } else out.push(`${rel} ${meta.isSymbolicLink() ? "link" : meta.size}`);
  }
  return out;
}

let failures = 0;
let checks = 0;

function diff(label: string, left: unknown, right: unknown): void {
  checks += 1;
  const a = JSON.stringify(left, null, 1).split("\n");
  const b = JSON.stringify(right, null, 1).split("\n");
  if (a.join("\n") === b.join("\n")) {
    console.log(`ok   ${label}`);
    return;
  }
  failures += 1;
  console.log(`FAIL ${label}`);
  const max = Math.max(a.length, b.length);
  let shown = 0;
  for (let i = 0; i < max && shown < 12; i += 1) {
    if (a[i] !== b[i]) {
      const near = a.slice(0, i).reverse().find((line) => line.includes('"path"')) ?? "";
      console.log(`  ${near.trim()}\n  bun : ${a[i] ?? "<none>"}\n  rust: ${b[i] ?? "<none>"}`);
      shown += 1;
    }
  }
}

function pair(builder: (home: string) => void): { bun: string; rust: string } {
  const bun = mkdtempSync(join(tmpdir(), "dl-par-b-"));
  const rust = mkdtempSync(join(tmpdir(), "dl-par-r-"));
  builder(bun);
  builder(rust);
  return { bun, rust };
}

const APP_NAMES: Record<string, string> = { alpha: "alpha", beta: "Beta", gamma: "Gamma", fake: "Fake Apple", noplist: "NoPlist" };

function place(arg: string, home: string): string {
  return arg
    .replace(/<HOME>/g, home)
    .replace(/<(alpha|beta|gamma|fake|noplist)>/g, (_match, name: string) => join(home, "Applications", `${APP_NAMES[name]}.app`));
}

function compareWith(
  label: string,
  args: string[],
  builder: (home: string) => void,
  selection?: (home: string) => string[],
  env: Record<string, string> = {},
): void {
  const { bun, rust } = pair(builder);
  const side = (engine: Engine, home: string): unknown => {
    const extra = args.map((arg) => place(arg, home));
    if (selection) {
      const file = join(home, "..", `sel-${engine}-${process.pid}.json`);
      writeFileSync(file, JSON.stringify(selection(home)));
      extra.push(file);
    }
    const run = exec(engine, home, extra, env);
    return { run: normalize(run, home), tree: tree(home).map((line) => line.split(home).join("<HOME>")) };
  };
  const left = side("bun", bun);
  const right = side("rust", rust);
  diff(label, left, right);
  rmSync(bun, { recursive: true, force: true });
  rmSync(rust, { recursive: true, force: true });
}

function compare(label: string, args: string[], withRules: boolean, selection?: (home: string) => string[]): void {
  compareWith(label, args, (home) => build(home, withRules), selection);
}

function plain(label: string, args: string[]): void {
  const home = mkdtempSync(join(tmpdir(), "dl-par-p-"));
  diff(label, normalize(exec("bun", home, args), home), normalize(exec("rust", home, args), home));
  rmSync(home, { recursive: true, force: true });
}

if (!existsSync(RUST)) throw new Error(`build the release binary first: ${RUST}`);

plain("version", ["version"]);
plain("version --json", ["version", "--json"]);
plain("--version", ["--version"]);
plain("rule list --json (bundled)", ["rule", "list", "--json"]);
plain("rule list", ["rule", "list"]);
plain("rule show gradle.version_cache", ["rule", "show", "gradle.version_cache"]);
plain("rule show missing", ["rule", "show", "nope", "--json"]);
plain("rule validate --json", ["rule", "validate", "--json"]);
plain("unknown flag --json", ["scan", "--bogus", "--json"]);
plain("unknown flag", ["scan", "--bogus"]);
plain("bad command --json", ["frobnicate", "--json"]);
plain("scan on empty HOME --json", ["scan", "--json"]);
plain("scan on empty HOME", ["scan"]);
plain("apply on empty HOME --json --yes", ["apply", "--json", "--yes"]);

compare("scan --json", ["scan", "--json"], false);
compare("scan human", ["scan"], false);
compare("scan --json with user rules", ["scan", "--json"], true);
compare("apply --json (no --yes, no tty)", ["apply", "--json"], false);
compare("apply --json --yes", ["apply", "--json", "--yes"], false);
compare("apply --json --yes with user rules", ["apply", "--json", "--yes"], true);
compare("apply human --yes", ["apply", "--yes"], false);
compare(
  "apply --yes --only-file subset",
  ["apply", "--json", "--yes", "--only-file"],
  false,
  (home) => [join(home, ".npm/_cacache"), join(home, "work/app1/build"), join(home, ".gradle/caches/8.5"), join(home, "nonexistent")],
);
compare("apply --yes --only-file empty", ["apply", "--json", "--yes", "--only-file"], false, () => []);

const UI = { DUSTLESS_UI_TESTING: "1" };
const apps = (label: string, args: string[], builder = buildApps, selection?: (home: string) => string[]): void =>
  compareWith(label, ["apps", ...args], builder, selection, UI);
const large = (label: string, args: string[]): void => compareWith(label, ["largefiles", ...args], buildLarge);
const lib = (home: string, rel: string): string => join(home, "Library", rel);

apps("apps --json", ["--json"]);
apps("apps human", []);
compareWith("apps --json on empty HOME", ["apps", "--json"], () => {}, undefined, UI);
compareWith("apps human on empty HOME", ["apps"], () => {}, undefined, UI);
compareWith("uninstall outside the seam never reaches a fixture app", ["apps", "--uninstall", "<alpha>", "--confirm", "--json"], buildApps);
apps("uninstall without --confirm", ["--uninstall", "<alpha>", "--json"]);
apps("uninstall --confirm --json", ["--uninstall", "<alpha>", "--confirm", "--json"]);
apps("uninstall --confirm human", ["--uninstall", "<alpha>", "--confirm"]);
apps("uninstall --purge --json", ["--uninstall", "<alpha>", "--confirm", "--purge", "--json"]);
apps("uninstall --bundle-only --json", ["--uninstall", "<alpha>", "--confirm", "--bundle-only", "--json"]);
apps("uninstall binary-plist app", ["--uninstall", "<beta>", "--confirm", "--json"]);
apps("uninstall apple app is refused", ["--uninstall", "<fake>", "--confirm", "--json"]);
apps("uninstall app not in inventory --json", ["--uninstall", "/Applications/Nope.app", "--confirm", "--json"]);
apps("uninstall app not in inventory", ["--uninstall", "/Applications/Nope.app", "--confirm"]);
apps("uninstall folder without Info.plist", ["--uninstall", "<noplist>", "--confirm", "--json"]);
apps("uninstall trash name collisions", ["--uninstall", "<gamma>", "--confirm", "--json"], buildCollision);
apps("uninstall --trash-dir", ["--uninstall", "<gamma>", "--confirm", "--json", "--trash-dir", "~/Elsewhere/Bin"]);
apps("uninstall missing flag value", ["--uninstall", "--json"]);
apps("unknown apps flag", ["--bogus", "--json"]);
apps(
  "uninstall --related-file subset",
  ["--uninstall", "<alpha>", "--confirm", "--json", "--related-file"],
  buildApps,
  (home) => [lib(home, "Caches/com.example.alpha"), lib(home, "Logs/com.example.alpha"), lib(home, "Logs/com.example.alpha")],
);
apps(
  "uninstall --related-file with a foreign path",
  ["--uninstall", "<alpha>", "--confirm", "--json", "--related-file"],
  buildApps,
  (home) => [lib(home, "Caches/com.example.alpha"), join(home, "Documents", "x")],
);
apps(
  "uninstall --related-file escaping HOME",
  ["--uninstall", "<alpha>", "--confirm", "--json", "--related-file"],
  buildApps,
  (home) => [join(home, "..", "escape")],
);
apps(
  "uninstall-related retry",
  ["--uninstall-related", "com.example.alpha", "--app", "<alpha>", "--confirm", "--json", "--related-file"],
  buildRetry,
  (home) => [lib(home, "Caches/com.example.alpha"), lib(home, "Preferences/com.example.alpha.plist"), lib(home, "Containers/com.example.ghost")],
);
apps(
  "uninstall-related --purge retry",
  ["--uninstall-related", "com.example.alpha", "--app", "<alpha>", "--confirm", "--purge", "--json", "--related-file"],
  buildRetry,
  (home) => [lib(home, "Caches/com.example.alpha"), lib(home, "Application Support/com.example.alpha")],
);
apps(
  "uninstall-related while the app exists",
  ["--uninstall-related", "com.example.alpha", "--app", "<alpha>", "--confirm", "--json", "--related-file"],
  buildApps,
  (home) => [lib(home, "Caches/com.example.alpha")],
);
apps(
  "uninstall-related not a leftover",
  ["--uninstall-related", "com.example.alpha", "--app", "<alpha>", "--confirm", "--json", "--related-file"],
  buildRetry,
  (home) => [join(home, "Documents")],
);
apps(
  "uninstall-related bad bundle id",
  ["--uninstall-related", "../../x", "--app", "<alpha>", "--confirm", "--json", "--related-file"],
  buildRetry,
  () => [],
);
apps(
  "uninstall-related apple bundle id",
  ["--uninstall-related", "com.apple.x", "--app", "<alpha>", "--confirm", "--json", "--related-file"],
  buildRetry,
  () => [],
);
apps(
  "uninstall-related without --confirm",
  ["--uninstall-related", "com.example.alpha", "--app", "<alpha>", "--json", "--related-file"],
  buildRetry,
  (home) => [lib(home, "Caches/com.example.alpha")],
);
apps(
  "uninstall-related app outside the app dirs",
  ["--uninstall-related", "com.example.alpha", "--app", "/tmp/Foo.app", "--confirm", "--json", "--related-file"],
  buildRetry,
  () => [],
);

large("largefiles --json", ["--json"]);
large("largefiles human", []);
large("largefiles --min-size 200KiB --json", ["--json", "--min-size", "200KiB"]);
large("largefiles --min-size 200KiB human", ["--min-size", "200KiB"]);
large("largefiles --min-size 1b --json", ["--json", "--min-size", "1b"]);
large("largefiles --min-size 100kb", ["--min-size", "100kb"]);
large("largefiles --min-size 300KiB", ["--json", "--min-size", "300KiB"]);
large("largefiles --min-size 1.5gb (empty human)", ["--min-size", "1.5gb"]);
large("largefiles --min-size 0 --limit 3", ["--json", "--min-size", "0", "--limit", "3"]);
large("largefiles --limit bad is ignored", ["--json", "--min-size", "100kb", "--limit", "abc"]);
large("largefiles --limit 0 is ignored", ["--json", "--min-size", "1mb", "--limit", "0"]);
large("largefiles --min-size nonsense --json", ["--json", "--min-size", "twenty"]);
large("largefiles --min-size nonsense", ["--min-size", "twenty"]);
large("largefiles --min-size missing value", ["--json", "--min-size"]);
large("largefiles --limit missing value", ["--json", "--limit"]);
large("largefiles unknown flag", ["--json", "--bogus"]);
const del = (label: string, rel: string, ...rest: string[]): void =>
  compareWith(label, ["largefiles", "--delete", `<HOME>/${rel}`, ...rest], buildLarge);
del("largefiles --delete without --confirm", "Downloads/film.mov", "--json");
del("largefiles --delete --confirm (trash collision)", "Downloads/film.mov", "--confirm", "--json");
del("largefiles --delete --confirm human", "Downloads/backup.tar", "--confirm");
del("largefiles --delete --trash-dir", "Downloads/backup.tar", "--confirm", "--json", "--trash-dir", "<HOME>/Bin");
del("largefiles --delete a symlink", "Downloads/film-link.mov", "--confirm", "--json");
del("largefiles --delete a protected symlink", "Downloads/home-link", "--confirm", "--json");
del("largefiles --delete via a symlinked parent", "downloads-alias/backup.tar", "--confirm", "--json");
del("largefiles --delete a directory", "Downloads", "--confirm", "--json");
del("largefiles --delete a red-listed file", "Documents/notes.bin", "--confirm", "--json");
del("largefiles --delete inside .git", "project/.git/objects/pack-0001", "--confirm", "--json");
del("largefiles --delete a missing file", "Downloads/ghost.mov", "--confirm", "--json");
del("largefiles --delete outside HOME", "../outside.bin", "--confirm", "--json");
compareWith("largefiles --delete with no value", ["largefiles", "--delete", "--json"], buildLarge);
function plainWith(label: string, args: string[], env: Record<string, string>): void {
  const home = mkdtempSync(join(tmpdir(), "dl-par-e-"));
  diff(label, normalize(exec("bun", home, args, env), home), normalize(exec("rust", home, args, env), home));
  rmSync(home, { recursive: true, force: true });
}

const SIM_UDIDS = ["11111111-AAAA-4AAA-8AAA-AAAAAAAAAAAA", "22222222-BBBB-4BBB-8BBB-BBBBBBBBBBBB", "33333333-CCCC-4CCC-8CCC-CCCCCCCCCCCC"];
const SIM_RUNTIME = "com.apple.CoreSimulator.SimRuntime.iOS-16-0";

function simulatorFixture(home: string, text: string): string {
  const file = join(home, "simctl.json");
  writeFileSync(file, text);
  return file;
}

function simulators(label: string, args: string[], text: string, seed: boolean): void {
  const side = (engine: Engine): unknown => {
    const home = mkdtempSync(join(tmpdir(), "dl-par-s-"));
    if (seed) {
      write(join(home, "Library/Developer/CoreSimulator/Devices", SIM_UDIDS[0]!, "data/blob"), 5_000);
      write(join(home, "Library/Developer/CoreSimulator/Devices", SIM_UDIDS[1]!, "data/blob"), 50_000);
    }
    const run = exec(engine, home, args, { DUSTLESS_UI_TESTING: "1", DUSTLESS_SIMCTL_FIXTURE: simulatorFixture(home, text) });
    const result = { run: normalize(run, home), tree: tree(home).map((line) => line.split(home).join("<HOME>")) };
    rmSync(home, { recursive: true, force: true });
    return result;
  };
  diff(label, side("bun"), side("rust"));
}

function mcpLine(line: string, home: string): unknown {
  const body = JSON.parse(line) as { result?: { content?: { text: string }[]; structuredContent?: unknown } };
  const text = body.result?.content?.[0]?.text;
  if (text !== undefined && body.result?.content) {
    const flat = text
      .replace(/\d+ms/g, "<ms>")
      .replace(/Free before: [^\n]*/g, "<free>")
      .replace(/Volume free space rose by [^\n]*/g, "<freed>")
      .replace(/\n\nkey [\s\S]*$/, "<doctor>");
    body.result.content[0]!.text = flat.includes("rules. Sizes are only known after scan") ? flat.split("\n")[0]! : flat;
  }
  return strip(body, home);
}

function mcp(label: string, messages: unknown[]): void {
  const input = `${messages.map((message) => JSON.stringify(message)).join("\n")}\n`;
  const run = (engine: Engine): unknown => {
    const home = mkdtempSync(join(tmpdir(), "dl-par-m-"));
    const out = exec(engine, home, ["mcp"], {}, input);
    const lines = out.stdout.split("\n").filter(Boolean).map((line) => mcpLine(line, home));
    rmSync(home, { recursive: true, force: true });
    return { code: out.code, lines };
  };
  diff(label, run("bun"), run("rust"));
}

function call(id: number, name: string, args?: unknown): unknown {
  return { jsonrpc: "2.0", id, method: "tools/call", params: args === undefined ? { name } : { name, arguments: args } };
}

const USER = { USER: "mac" };
plainWith("awdl --print-privilege --json", ["awdl", "--print-privilege", "--json"], USER);
plainWith("awdl --print-privilege", ["awdl", "--print-privilege"], USER);
plainWith("awdl --print-privilege hostile user", ["awdl", "--print-privilege", "--json"], { USER: "mac ALL=(root) NOPASSWD: /bin/sh" });
plainWith("power --print-privilege --json", ["power", "--print-privilege", "--json"], USER);
plainWith("power --print-privilege", ["power", "--print-privilege"], USER);
plainWith("net --print-privilege --json", ["net", "--print-privilege", "--json"], USER);
plain("awdl --on --off", ["awdl", "--on", "--off", "--json"]);
plain("power bad mode", ["power", "--low-power-mode", "maybe", "--json"]);
plain("awdl --json", ["awdl", "--json"]);
plain("awdl", ["awdl"]);
plain("power --json", ["power", "--json"]);
plain("power", ["power"]);
plain("net --advanced --json", ["net", "--advanced", "--json"]);
plain("net --advanced", ["net", "--advanced"]);
plain("net --dry-run (all ops) --json", ["net", "--dry-run", "--reset-dns", "--renew-dhcp", "--clear-arp", "--reset-mtu", "--flush-routing", "--json"]);
plain("net --dry-run default", ["net", "--dry-run"]);
plain("ram --kill 1", ["ram", "--kill", "1", "--json"]);
plain("ram --kill missing pid", ["ram", "--kill", "99999999", "--confirm", "--json"]);
plain("ram --kill bad", ["ram", "--kill", "abc", "--json"]);
plain("ram --kill human", ["ram", "--kill", "1"]);
compare("rule add single path", ["rule", "add", "my.rule", "green", "desc của tôi", "download", "~/.mycache"], false);
compare("rule add refuses ~/*", ["rule", "add", "evil.green", "green", "test rule", "download", "~/*"], true);
compare("rule add refuses bad tier", ["rule", "add", "my.badtier", "purple", "desc", "download", "~/.bad"], true);
compare("rule add refuses injected id", ["rule", "add", "my.rule\n- id: evil", "green", "desc", "download", "~/.bad"], true);
compare("rule add refuses missing recovery", ["rule", "add", "my.other", "green", "desc", "~/.bad"], false);
compare("rule add numeric id", ["rule", "add", "123", "green", "numeric id", "download", "~/.numeric"], true);

function seeded(body: (home: string) => string): (home: string) => void {
  return (home) => {
    build(home, false);
    mkdirSync(join(home, ".config/dustless"), { recursive: true });
    writeFileSync(join(home, ".config/dustless/ignore.json"), body(home));
  };
}

const seedList = seeded((home) =>
  JSON.stringify([
    { ruleId: "project.node_modules", path: join(home, "work") },
    { ruleId: "npm.cacache", path: `${join(home, ".npm/_cacache")}/` },
    { ruleId: "gone.rule", path: join(home, "gone") },
  ]),
);
const seedBroken = seeded(() => "{}");
const ignoring = (label: string, args: string[], builder = seedList): void => compareWith(label, args, builder);

ignoring("ignore list --json", ["ignore", "list", "--json"]);
ignoring("ignore list", ["ignore", "list"]);
compare("ignore list --json (empty)", ["ignore", "list", "--json"], false);
compare("ignore list (empty)", ["ignore", "list"], false);
ignoring("ignore list with an argument", ["ignore", "list", "extra", "--json"]);
ignoring("scan --json with an ignore list", ["scan", "--json"]);
ignoring("scan human with an ignore list", ["scan"]);
ignoring("apply --json --yes with an ignore list", ["apply", "--json", "--yes"]);
compareWith(
  "apply --only-file naming ignored items",
  ["apply", "--json", "--yes", "--only-file"],
  seedList,
  (home) => [join(home, ".npm/_cacache"), join(home, "work/app1/node_modules"), join(home, ".cache/uv")],
);
ignoring("ignore add --json", ["ignore", "add", "npm.npx", "~/.npm/_npx/", "--json"]);
ignoring("ignore add human", ["ignore", "add", "npm.npx", "~/.npm/_npx"]);
ignoring("ignore add duplicate --json", ["ignore", "add", "npm.cacache", "~/.npm/_cacache", "--json"]);
ignoring("ignore add duplicate", ["ignore", "add", "npm.cacache", "<HOME>/.npm/_cacache"]);
ignoring("ignore add to an empty list", ["ignore", "add", "npm.npx", "<HOME>/.npm/_npx", "--json"], (home) => build(home, false));
ignoring("ignore add unknown rule --json", ["ignore", "add", "no.such", "~/x", "--json"]);
ignoring("ignore add unknown rule", ["ignore", "add", "no.such", "~/x"]);
ignoring("ignore add outside HOME --json", ["ignore", "add", "npm.npx", "/etc", "--json"]);
ignoring("ignore add HOME itself", ["ignore", "add", "npm.npx", "~"]);
ignoring("ignore add a red path --json", ["ignore", "add", "npm.npx", "~/Documents/x", "--json"]);
ignoring("ignore add usage", ["ignore", "add", "npm.npx"]);
ignoring("ignore add usage --json", ["ignore", "add", "--json"]);
ignoring("ignore remove --json", ["ignore", "remove", "project.node_modules", "~/work", "--json"]);
ignoring("ignore remove human", ["ignore", "remove", "npm.cacache", "~/.npm/_cacache"]);
ignoring("ignore remove stale rule", ["ignore", "remove", "gone.rule", "~/gone", "--json"]);
ignoring("ignore remove missing --json", ["ignore", "remove", "npm.npx", "~/nothing", "--json"]);
ignoring("ignore remove missing", ["ignore", "remove", "npm.npx", "~/nothing"]);
ignoring("ignore bad subcommand", ["ignore", "frobnicate"]);
ignoring("ignore unknown flag", ["ignore", "list", "--bogus", "--json"]);
ignoring("scan with a malformed ignore file", ["scan", "--json"], seedBroken);
ignoring("apply with a malformed ignore file", ["apply", "--json", "--yes"], seedBroken);
ignoring("ignore list with a malformed ignore file", ["ignore", "list"], seedBroken);
const entry = (name: string, udid: string, available: boolean): unknown =>
  available
    ? { name, udid, isAvailable: true, state: "Shutdown" }
    : { name, udid, isAvailable: false, state: "Shutdown", availabilityError: "runtime profile not found" };
const SIM_LIST = JSON.stringify({
  devices: {
    [SIM_RUNTIME]: [entry("iPhone 14", SIM_UDIDS[0]!, false), entry("iPhone 14 Pro", SIM_UDIDS[1]!, false), entry("iPhone 15", "44444444-DDDD-4DDD-8DDD-DDDDDDDDDDDD", true)],
    "com.apple.CoreSimulator.SimRuntime.watchOS-9-0": [entry("Apple Watch", SIM_UDIDS[2]!, false), entry("bad", "../../x", false)],
  },
});
simulators("simulators --json", ["simulators", "--json"], SIM_LIST, true);
simulators("simulators human", ["simulators"], SIM_LIST, true);
simulators("simulators empty --json", ["simulators", "--json"], JSON.stringify({ devices: {} }), false);
simulators("simulators empty human", ["simulators"], JSON.stringify({ devices: {} }), false);
simulators("simulators malformed --json", ["simulators", "--json"], "{oops", false);
simulators("simulators malformed human", ["simulators"], "{oops", false);
simulators("simulators wrong shape", ["simulators", "--json"], "[]", false);
simulators("simulators --delete-unavailable without --confirm", ["simulators", "--delete-unavailable", "--json"], SIM_LIST, true);
simulators("simulators --delete-unavailable without --confirm human", ["simulators", "--delete-unavailable"], SIM_LIST, true);
simulators("simulators --delete-unavailable --confirm --json", ["simulators", "--delete-unavailable", "--confirm", "--json"], SIM_LIST, true);
simulators("simulators --delete-unavailable --confirm human", ["simulators", "--delete-unavailable", "--confirm"], SIM_LIST, true);
simulators("simulators --delete-unavailable --confirm empty", ["simulators", "--delete-unavailable", "--confirm", "--json"], JSON.stringify({ devices: {} }), false);
simulators("simulators --delete-unavailable --confirm malformed", ["simulators", "--delete-unavailable", "--confirm", "--json"], "{oops", false);
plain("simulators unknown flag", ["simulators", "--bogus", "--json"]);
plain("simulators --json (real xcrun)", ["simulators", "--json"]);
plain("simulators --delete-unavailable refuses without --confirm (real xcrun)", ["simulators", "--delete-unavailable", "--json"]);

mcp("mcp protocol", [
  { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18" } },
  { jsonrpc: "2.0", id: 2, method: "initialize", params: { protocolVersion: "1999" } },
  { jsonrpc: "2.0", method: "notifications/initialized" },
  { jsonrpc: "2.0", id: 3, method: "tools/list" },
  { jsonrpc: "2.0", id: 4, method: "ping" },
  { jsonrpc: "2.0", id: 5, method: "nope" },
  { jsonrpc: "2.0", id: "x", method: "" },
  [1, 2],
  { id: 4 },
  { jsonrpc: "2.0", id: null, method: "ping" },
]);
mcp("mcp tools", [
  call(6, "list_rules"),
  call(7, "list_rules", { tier: "yellow" }),
  call(8, "list_rules", { tier: "purple" }),
  call(9, "scan", { roots: [tmpdir()] }),
  call(10, "scan", { rule_id: "nope", roots: [tmpdir()] }),
  call(11, "scan", { min_bytes: -1 }),
  call(12, "scan", { roots: "x" }),
  call(13, "apply", { rule_ids: ["npm.cacache"] }),
  call(14, "apply", { rule_ids: ["made.up"], confirm: true }),
  call(15, "apply", { rule_ids: "npm.cacache", confirm: true }),
  call(16, "apply", {}),
  call(17, "apply", { rule_ids: ["npm.cacache"], tier: "red" }),
  call(18, "nothing"),
  call(19, "scan", [1]),
]);

console.log(`\n${checks - failures}/${checks} parity checks match`);
process.exit(failures === 0 ? 0 : 1);
