import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseListing } from "../src/core/apply.ts";
import type { Runner, RunResult } from "../src/core/net/run.ts";
import {
  allowlisted,
  deleteUnavailableSimulators,
  listSimulators,
  simulatorsExitCode,
  SIMCTL_DELETE,
  SIMCTL_LIST,
  XCRUN,
} from "../src/core/simulators/index.ts";
import { parseUnavailable } from "../src/core/simulators/parse.ts";

const A = "11111111-AAAA-4AAA-8AAA-AAAAAAAAAAAA";
const B = "22222222-BBBB-4BBB-8BBB-BBBBBBBBBBBB";
const C = "33333333-CCCC-4CCC-8CCC-CCCCCCCCCCCC";
const OK = "44444444-DDDD-4DDD-8DDD-DDDDDDDDDDDD";
const IOS = "com.apple.CoreSimulator.SimRuntime.iOS-16-0";
const WATCH = "com.apple.CoreSimulator.SimRuntime.watchOS-9-0";

type Entry = { name: string; udid: string; isAvailable: boolean; state?: string; availabilityError?: string };

function simctl(devices: Record<string, Entry[]>): string {
  return JSON.stringify({ devices });
}

function entry(name: string, udid: string, available = false): Entry {
  return available
    ? { name, udid, isAvailable: true, state: "Shutdown" }
    : { name, udid, isAvailable: false, state: "Shutdown", availabilityError: "runtime profile not found" };
}

const FIXTURE = simctl({
  [IOS]: [entry("iPhone 14", A), entry("iPhone 14 Pro", B), entry("iPhone 15", OK, true)],
  [WATCH]: [entry("Apple Watch", C)],
});

let home = "";
const tools = () => true;

function seed(udid: string, bytes: number): void {
  const dir = join(home, "Library/Developer/CoreSimulator/Devices", udid);
  mkdirSync(join(dir, "data"), { recursive: true });
  writeFileSync(join(dir, "data", "blob"), "x".repeat(bytes));
}

function devicePath(udid: string): string {
  return join(home, "Library/Developer/CoreSimulator/Devices", udid);
}

function fake(preset: Partial<Record<"list" | "delete", Partial<RunResult>>> = {}, onDelete?: () => void) {
  const calls: { cmd: string; args: string[] }[] = [];
  const run: Runner = async (cmd, args) => {
    calls.push({ cmd, args });
    const which = args[1] === "delete" ? "delete" : "list";
    if (which === "delete") onDelete?.();
    const p = preset[which];
    const ok = p?.ok ?? true;
    return { ok, code: ok ? 0 : p?.code ?? 1, out: p?.out ?? (which === "list" ? FIXTURE : ""), err: p?.err ?? "" };
  };
  return { run, calls };
}

beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), "dustless-sim-"));
});

afterEach(() => {
  rmSync(home, { recursive: true, force: true });
});

describe("parseUnavailable", () => {
  test("keeps only unavailable devices with a valid udid", () => {
    const parsed = parseUnavailable(
      simctl({ [IOS]: [entry("iPhone 14", A), entry("iPhone 15", OK, true), entry("evil", "../../etc")] }),
    );
    expect(parsed).toEqual([
      { name: "iPhone 14", udid: A, runtime: IOS, state: "Shutdown", availabilityError: "runtime profile not found" },
    ]);
  });

  test("empty, malformed and wrongly shaped output", () => {
    expect(parseUnavailable(simctl({}))).toEqual([]);
    expect(parseUnavailable(simctl({ [IOS]: [] }))).toEqual([]);
    expect(parseUnavailable("not json")).toBeNull();
    expect(parseUnavailable("[]")).toBeNull();
    expect(parseUnavailable("{}")).toBeNull();
    expect(parseUnavailable(JSON.stringify({ devices: { [IOS]: "x" } }))).toBeNull();
  });
});

describe("allowlisted", () => {
  test("only the two simctl argv shapes reach the runner", async () => {
    const { run, calls } = fake();
    const guard = allowlisted(run);
    expect((await guard(XCRUN, [...SIMCTL_LIST])).ok).toBe(true);
    expect((await guard(XCRUN, [...SIMCTL_DELETE])).ok).toBe(true);
    for (const [cmd, args] of [
      [XCRUN, ["simctl", "erase", "all"]],
      [XCRUN, ["simctl", "delete", "all"]],
      [XCRUN, ["simctl", "delete", "unavailable", "extra"]],
      [XCRUN, ["simctl", "list", "devices"]],
      ["xcrun", [...SIMCTL_LIST]],
      ["/bin/rm", ["-rf", "/"]],
    ] as const) {
      const refused = await guard(cmd, [...args]);
      expect(refused.ok).toBe(false);
      expect(refused.err).toContain("not an allowed simulator command");
    }
    expect(calls).toHaveLength(2);
  });
});

describe("listSimulators", () => {
  test("lists unavailable devices with measured sizes, largest first", async () => {
    seed(A, 4096);
    seed(B, 40_960);
    const { run, calls } = fake();
    const report = await listSimulators({ run, platform: "mac", tools, home });
    expect(calls).toEqual([{ cmd: XCRUN, args: [...SIMCTL_LIST] }]);
    expect(report.status).toBe("ok");
    expect(report.devices.map((d) => d.udid)).toEqual([B, A, C]);
    expect(report.devices[0]?.path).toBe(devicePath(B));
    expect(report.devices[0]?.runtime).toBe(IOS);
    expect(report.devices[0]?.bytes).toBeGreaterThanOrEqual(40_960);
    expect(report.devices[2]?.bytes).toBeNull();
    expect(report.totalBytes).toBe((report.devices[0]?.bytes ?? 0) + (report.devices[1]?.bytes ?? 0));
    expect(report.deletion).toBeNull();
  });

  test("an empty list is ok with a zero total", async () => {
    const report = await listSimulators({ run: fake({ list: { out: simctl({}) } }).run, platform: "mac", tools, home });
    expect(report).toMatchObject({ status: "ok", devices: [], totalBytes: 0, message: null });
  });

  test("not macOS is unsupported and never calls the runner", async () => {
    const { run, calls } = fake();
    const report = await listSimulators({ run, platform: "linux", home });
    expect(report.status).toBe("unsupported");
    expect(calls).toHaveLength(0);
    expect(simulatorsExitCode(report)).toBe(0);
  });

  test("without developer tools xcrun is never started, so macOS cannot raise its install dialog", async () => {
    const { run, calls } = fake();
    const report = await listSimulators({ run, platform: "mac", home, tools: () => false });
    expect(report.status).toBe("unavailable");
    expect(report.message).toContain("not installed");
    expect(calls).toHaveLength(0);
    const refused = await deleteUnavailableSimulators(true, { run, platform: "mac", home, tools: () => false });
    expect(refused.status).toBe("unavailable");
    expect(calls).toHaveLength(0);
  });

  test("a runner that cannot start xcrun is unavailable", async () => {
    const report = await listSimulators({ run: fake({ list: { ok: false, code: -1, out: "" } }).run, platform: "mac", tools, home });
    expect(report.status).toBe("unavailable");
    expect(simulatorsExitCode(report)).toBe(1);
  });

  test("a missing developer tool is unavailable and any other failure is an error", async () => {
    const missing = await listSimulators({
      run: fake({ list: { ok: false, code: 72, err: 'xcrun: error: unable to find utility "simctl"' } }).run,
      platform: "mac",
      home,
    });
    expect(missing.status).toBe("unavailable");
    const broken = await listSimulators({ run: fake({ list: { ok: false, code: 3, err: "boom" } }).run, platform: "mac", tools, home });
    expect(broken).toMatchObject({ status: "error", message: "boom", devices: [] });
    const silent = await listSimulators({ run: fake({ list: { ok: false, code: 3 } }).run, platform: "mac", tools, home });
    expect(silent.message).toBe("xcrun exited with code 3");
  });

  test("malformed JSON is an error and never a guessed empty list", async () => {
    const report = await listSimulators({ run: fake({ list: { out: "{oops" } }).run, platform: "mac", tools, home });
    expect(report.status).toBe("error");
    expect(report.devices).toEqual([]);
    expect(simulatorsExitCode(report)).toBe(1);
  });
});

describe("deleteUnavailableSimulators", () => {
  const idle = async () => false;

  test("refuses without --confirm and runs nothing", async () => {
    const { run, calls } = fake();
    const report = await deleteUnavailableSimulators(false, { run, platform: "mac", tools, home, running: idle });
    expect(report.deletion).toMatchObject({ status: "refused", reason: "confirm_required" });
    expect(calls).toHaveLength(0);
    expect(simulatorsExitCode(report)).toBe(1);
  });

  test("not macOS is unsupported", async () => {
    const { run, calls } = fake();
    const report = await deleteUnavailableSimulators(true, { run, platform: "win", home });
    expect(report.status).toBe("unsupported");
    expect(calls).toHaveLength(0);
  });

  test("refuses while Simulator is running and keeps the preview", async () => {
    seed(A, 4096);
    const { run, calls } = fake();
    const report = await deleteUnavailableSimulators(true, { run, platform: "mac", tools, home, running: async () => true });
    expect(report.deletion).toMatchObject({ status: "refused", reason: "simulator_running" });
    expect(report.devices).toHaveLength(3);
    expect(calls.map((call) => call.args[1])).toEqual(["list"]);
    expect(existsSync(devicePath(A))).toBe(true);
  });

  test("refuses when the running check cannot be made", async () => {
    const { run, calls } = fake();
    const report = await deleteUnavailableSimulators(true, { run, platform: "mac", tools, home, running: async () => null });
    expect(report.deletion).toMatchObject({ status: "refused", reason: "busy_check_unavailable" });
    expect(calls.map((call) => call.args[1])).toEqual(["list"]);
  });

  test("nothing to delete runs nothing", async () => {
    const { run, calls } = fake({ list: { out: simctl({}) } });
    const report = await deleteUnavailableSimulators(true, { run, platform: "mac", tools, home, running: idle });
    expect(report.deletion).toMatchObject({ status: "none", outcomes: [], freedBytes: 0 });
    expect(calls.map((call) => call.args[1])).toEqual(["list"]);
    expect(simulatorsExitCode(report)).toBe(0);
  });

  test("reports each device and counts freed bytes only for the ones that are gone", async () => {
    seed(A, 4096);
    seed(B, 40_960);
    seed(C, 8192);
    const before = await listSimulators({ run: fake().run, platform: "mac", tools, home });
    const sizeOf = (udid: string) => before.devices.find((d) => d.udid === udid)?.bytes ?? -1;
    const { run, calls } = fake({}, () => {
      rmSync(devicePath(A), { recursive: true });
      rmSync(devicePath(B), { recursive: true });
    });
    const report = await deleteUnavailableSimulators(true, { run, platform: "mac", tools, home, running: idle });
    expect(calls.map((call) => call.args.join(" "))).toEqual([
      SIMCTL_LIST.join(" "),
      SIMCTL_DELETE.join(" "),
      SIMCTL_LIST.join(" "),
    ]);
    const outcomes = Object.fromEntries((report.deletion?.outcomes ?? []).map((o) => [o.udid, o]));
    expect(outcomes[A]).toMatchObject({ status: "deleted", bytes: sizeOf(A) });
    expect(outcomes[B]).toMatchObject({ status: "deleted", bytes: sizeOf(B) });
    expect(outcomes[C]).toMatchObject({ status: "still-present", bytes: 0 });
    expect(outcomes[C]?.detail).toContain("still exists");
    expect(report.deletion).toMatchObject({ status: "ran", freedBytes: sizeOf(A) + sizeOf(B) });
    expect(existsSync(devicePath(C))).toBe(true);
    expect(simulatorsExitCode(report)).toBe(1);
  });

  test("a device that was never measured is deleted with unknown bytes", async () => {
    const report = await deleteUnavailableSimulators(true, { run: fake().run, platform: "mac", tools, home, running: idle });
    expect(report.deletion?.outcomes.every((o) => o.status === "deleted" && o.bytes === null)).toBe(true);
    expect(report.deletion?.freedBytes).toBe(0);
    expect(simulatorsExitCode(report)).toBe(0);
  });

  test("a failing simctl marks the devices still on disk as failed", async () => {
    seed(A, 4096);
    const { run } = fake({ delete: { ok: false, code: 1, err: "CoreSimulatorService busy" } });
    const report = await deleteUnavailableSimulators(true, { run, platform: "mac", tools, home, running: idle });
    expect(report.deletion).toMatchObject({ status: "failed", reason: "simctl_failed", detail: "CoreSimulatorService busy" });
    const first = report.deletion?.outcomes.find((o) => o.udid === A);
    expect(first).toMatchObject({ status: "failed", bytes: 0, detail: "CoreSimulatorService busy" });
    expect(existsSync(devicePath(A))).toBe(true);
    expect(simulatorsExitCode(report)).toBe(1);
  });

  test("a list failure before deleting stops everything", async () => {
    const { run, calls } = fake({ list: { out: "garbage" } });
    const report = await deleteUnavailableSimulators(true, { run, platform: "mac", tools, home, running: idle });
    expect(report.status).toBe("error");
    expect(report.deletion).toBeNull();
    expect(calls.map((call) => call.args[1])).toEqual(["list"]);
  });
});

describe("Simulator process detection", () => {
  test("recognises the app inside Xcode and a standalone copy", () => {
    const seen = (line: string) => parseListing(line, false).some((entry) => entry.tools.has("simulator"));
    expect(seen("/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator -psn_0_1")).toBe(true);
    expect(seen("/Applications/Simulator.app/Contents/MacOS/Simulator")).toBe(true);
    expect(seen("/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/SimulatorTrampoline")).toBe(false);
    expect(seen("/usr/bin/xcrun simctl list")).toBe(false);
  });
});
