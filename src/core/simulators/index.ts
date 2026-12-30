import { existsSync } from "node:fs";
import { lstat } from "node:fs/promises";
import { join } from "node:path";
import type { Platform } from "../../types.ts";
import { runningCommands } from "../apply.ts";
import { runner, type RunResult, type Runner } from "../net/run.ts";
import { HOME, platform } from "../paths.ts";
import { treeUsage } from "../space.ts";
import { parseUnavailable, type ParsedDevice } from "./parse.ts";
import type { DeviceOutcome, SimulatorDeletion, SimulatorDevice, SimulatorReport, SimulatorStatus } from "./types.ts";

export type { DeviceOutcome, SimulatorDeletion, SimulatorDevice, SimulatorReport, SimulatorStatus } from "./types.ts";

export const XCRUN = "/usr/bin/xcrun";
export const SIMCTL_LIST: readonly string[] = ["simctl", "list", "devices", "-j"];
export const SIMCTL_DELETE: readonly string[] = ["simctl", "delete", "unavailable"];
export const SIMCTL_ALLOWLIST: readonly (readonly string[])[] = [SIMCTL_LIST, SIMCTL_DELETE];

const LIST_TIMEOUT = 30_000;
const DELETE_TIMEOUT = 300_000;
const DEVICES_DIR = ["Library", "Developer", "CoreSimulator", "Devices"];
const NO_TOOL = ["unable to find utility", "no developer tools", "xcode-select", "requires xcode"];

export type SimulatorOptions = {
  run?: Runner;
  running?: () => Promise<boolean | null>;
  platform?: Platform;
  home?: string;
  tools?: () => boolean;
};

export function developerToolsInstalled(): boolean {
  return existsSync("/var/db/xcode_select_link") || existsSync("/Library/Developer/CommandLineTools");
}

export function allowlisted(run: Runner): Runner {
  return async (cmd, args) => {
    const allowed = cmd === XCRUN && SIMCTL_ALLOWLIST.some((shape) => shape.length === args.length && shape.every((part, at) => part === args[at]));
    if (allowed) return await run(cmd, args);
    return { ok: false, code: -1, out: "", err: `${cmd} ${args.join(" ")} is not an allowed simulator command` };
  };
}

function report(p: Platform, status: SimulatorStatus, message: string | null): SimulatorReport {
  return { platform: p, status, message, devices: [], totalBytes: 0, deletion: null };
}

function failure(p: Platform, res: RunResult): SimulatorReport {
  const err = res.err.trim();
  const lower = err.toLowerCase();
  const unreachable = res.code === -1 && err === "" && res.out.trim() === "";
  if (unreachable || NO_TOOL.some((phrase) => lower.includes(phrase))) {
    return report(p, "unavailable", err || "xcrun did not start or did not answer in time");
  }
  return report(p, "error", err || `xcrun exited with code ${res.code}`);
}

function bySize(a: SimulatorDevice, b: SimulatorDevice): number {
  const gap = (b.bytes ?? -1) - (a.bytes ?? -1);
  if (gap !== 0) return gap;
  return a.udid < b.udid ? -1 : a.udid > b.udid ? 1 : 0;
}

async function measure(device: ParsedDevice, home: string): Promise<SimulatorDevice> {
  const path = join(home, ...DEVICES_DIR, device.udid);
  const usage = await treeUsage(path);
  return { ...device, path, bytes: usage === null ? null : usage.bytes };
}

export async function listSimulators(opts: SimulatorOptions = {}): Promise<SimulatorReport> {
  const p = opts.platform ?? platform;
  if (p !== "mac") return report(p, "unsupported", "Simulators only exist on macOS");
  if (!(opts.tools ?? developerToolsInstalled)()) return report(p, "unavailable", "Xcode or its command line tools are not installed");
  const run = allowlisted(opts.run ?? runner(LIST_TIMEOUT));
  const res = await run(XCRUN, [...SIMCTL_LIST]);
  if (!res.ok) return failure(p, res);
  const parsed = parseUnavailable(res.out);
  if (parsed === null) return report(p, "error", "xcrun simctl returned output that is not simulator JSON");
  const home = opts.home ?? HOME;
  const devices = (await Promise.all(parsed.map((device) => measure(device, home)))).sort(bySize);
  const totalBytes = devices.reduce((sum, device) => sum + (device.bytes ?? 0), 0);
  return { platform: p, status: "ok", message: null, devices, totalBytes, deletion: null };
}

async function simulatorRunning(): Promise<boolean | null> {
  const listing = await runningCommands();
  return listing === null ? null : listing.entries.some((entry) => entry.tools.has("simulator"));
}

async function present(path: string): Promise<boolean> {
  return await lstat(path).then(
    () => true,
    (error: NodeJS.ErrnoException) => error.code !== "ENOENT",
  );
}

function refused(base: SimulatorReport, reason: string, detail: string): SimulatorReport {
  return { ...base, deletion: { status: "refused", reason, detail, outcomes: [], freedBytes: 0 } };
}

async function outcome(device: SimulatorDevice, res: RunResult): Promise<DeviceOutcome> {
  const who = { udid: device.udid, name: device.name, runtime: device.runtime };
  if (!(await present(device.path))) return { ...who, status: "deleted", bytes: device.bytes, detail: null };
  if (!res.ok) {
    return { ...who, status: "failed", bytes: 0, detail: res.err.trim() || `simctl delete unavailable failed (exit ${res.code})` };
  }
  return { ...who, status: "still-present", bytes: 0, detail: "the device directory still exists after simctl delete unavailable" };
}

export async function deleteUnavailableSimulators(confirm: boolean, opts: SimulatorOptions = {}): Promise<SimulatorReport> {
  const p = opts.platform ?? platform;
  if (p !== "mac") return report(p, "unsupported", "Simulators only exist on macOS");
  if (!confirm) return refused(report(p, "ok", null), "confirm_required", "--confirm is required to delete simulators");
  const before = await listSimulators(opts);
  if (before.status !== "ok") return before;
  if (before.devices.length === 0) {
    return { ...before, deletion: { status: "none", reason: null, detail: "no unavailable simulators", outcomes: [], freedBytes: 0 } };
  }
  const running = await (opts.running ?? simulatorRunning)();
  if (running === null) return refused(before, "busy_check_unavailable", "could not check whether Simulator is running");
  if (running) return refused(before, "simulator_running", "Simulator is running; quit it first");

  const res = await allowlisted(opts.run ?? runner(DELETE_TIMEOUT))(XCRUN, [...SIMCTL_DELETE]);
  const outcomes = await Promise.all(before.devices.map((device) => outcome(device, res)));
  const after = await listSimulators(opts);
  const deletion: SimulatorDeletion = {
    status: res.ok ? "ran" : "failed",
    reason: res.ok ? null : "simctl_failed",
    detail: res.ok ? "simctl delete unavailable finished" : res.err.trim() || `simctl delete unavailable failed (exit ${res.code})`,
    outcomes,
    freedBytes: outcomes.reduce((sum, entry) => sum + (entry.status === "deleted" ? entry.bytes ?? 0 : 0), 0),
  };
  return { ...after, deletion };
}

export function simulatorsExitCode(result: SimulatorReport): 0 | 1 {
  if (result.status === "unavailable" || result.status === "error") return 1;
  const deletion = result.deletion;
  if (!deletion) return 0;
  if (deletion.status === "refused" || deletion.status === "failed") return 1;
  return deletion.outcomes.some((entry) => entry.status !== "deleted") ? 1 : 0;
}
