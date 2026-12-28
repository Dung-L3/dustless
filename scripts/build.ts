import { chmod, mkdir, readFile, writeFile } from "node:fs/promises";
import { spawn } from "node:child_process";
import { dirname } from "node:path";

const outfile = process.env["OUTFILE"] ?? "dist/dustless";
const target = process.env["BUN_TARGET"];
const minify = process.env["NO_MINIFY"] ? [] : ["--minify"];

// macOS ships the Rust engine (engine-rs, docs/DECISIONS.md 212); Linux and Windows keep the Bun binary
// until the crate is built and tested there. DUSTLESS_ENGINE_IMPL=bun forces the Bun binary on macOS.
const RUST_TARGETS: Record<string, string> = { "bun-darwin-arm64": "aarch64-apple-darwin", "bun-darwin-x64": "x86_64-apple-darwin" };
const rust = process.env["DUSTLESS_ENGINE_IMPL"] !== "bun" && (target ? target in RUST_TARGETS : process.platform === "darwin");

await mkdir(dirname(outfile), { recursive: true });

function exec(cmd: string, args: string[]): Promise<number> {
  return new Promise<number>((resolve) => {
    spawn(cmd, args, { stdio: "inherit" }).on("close", (c) => resolve(c ?? 1));
  });
}

async function buildRust(): Promise<number> {
  const triple = target ? RUST_TARGETS[target] : undefined;
  const built = await exec("cargo", [
    "build", "--release", "--locked", "--manifest-path", "engine-rs/Cargo.toml",
    ...(triple ? ["--target", triple] : []),
  ]);
  if (built !== 0) return built;
  // writeFile, not copyFile: the e2e harness compares this file's mtime with its inputs.
  await writeFile(outfile, await readFile(`engine-rs/target/${triple ? `${triple}/` : ""}release/dustless`));
  await chmod(outfile, 0o755);
  return 0;
}

const code = rust
  ? await buildRust()
  : await exec(process.execPath, [
      "build",
      "--compile",
      ...minify,
      ...(target ? [`--target=${target}`] : []),
      `--outfile=${outfile}`,
      "src/cli.ts",
    ]);

if (code === 0 && process.platform === "darwin" && !outfile.endsWith(".exe")) {
  await new Promise<void>((resolve) => {
    spawn("codesign", ["--force", "--sign", "-", outfile], { stdio: "inherit" }).on("close", () =>
      resolve(),
    );
  });
}

process.exit(code);