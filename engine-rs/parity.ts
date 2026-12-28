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
  const env = { ...process.env, HOME: home, NO_COLOR: "1", ...extraEnv };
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
      .replace(/Dung lượng trống của volume tăng [^\n]*/g, "<freed>");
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

function pair(withRules: boolean): { bun: string; rust: string } {
  const bun = mkdtempSync(join(tmpdir(), "dl-par-b-"));
  const rust = mkdtempSync(join(tmpdir(), "dl-par-r-"));
  build(bun, withRules);
  build(rust, withRules);
  return { bun, rust };
}

function compare(label: string, args: string[], withRules: boolean, selection?: (home: string) => string[]): void {
  const { bun, rust } = pair(withRules);
  const side = (engine: Engine, home: string): unknown => {
    const extra = [...args];
    if (selection) {
      const file = join(home, "..", `sel-${engine}-${process.pid}.json`);
      writeFileSync(file, JSON.stringify(selection(home)));
      extra.push(file);
    }
    const run = exec(engine, home, extra);
    return { run: normalize(run, home), tree: tree(home).map((line) => line.split(home).join("<HOME>")) };
  };
  const left = side("bun", bun);
  const right = side("rust", rust);
  diff(label, left, right);
  rmSync(bun, { recursive: true, force: true });
  rmSync(rust, { recursive: true, force: true });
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

function plainWith(label: string, args: string[], env: Record<string, string>): void {
  const home = mkdtempSync(join(tmpdir(), "dl-par-e-"));
  diff(label, normalize(exec("bun", home, args, env), home), normalize(exec("rust", home, args, env), home));
  rmSync(home, { recursive: true, force: true });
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
