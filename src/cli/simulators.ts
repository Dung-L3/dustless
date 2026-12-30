import { readFileSync } from "node:fs";
import type { Runner } from "../core/net/run.ts";
import { writeOut } from "../core/output.ts";
import {
  deleteUnavailableSimulators,
  listSimulators,
  simulatorsExitCode,
  SIMCTL_DELETE,
  type DeviceOutcome,
  type SimulatorReport,
} from "../core/simulators/index.ts";
import { bold, bytesOf, dim, flag, paint, say } from "./context.ts";

function fixtureRunner(): Runner | undefined {
  const file = process.env["DUSTLESS_SIMCTL_FIXTURE"];
  if (process.env["DUSTLESS_UI_TESTING"] !== "1" || !file) return undefined;
  return async (_cmd, args) => {
    if (args[1] === SIMCTL_DELETE[1]) return { ok: true, code: 0, out: "", err: "" };
    try {
      return { ok: true, code: 0, out: readFileSync(file, "utf8"), err: "" };
    } catch {
      return { ok: false, code: 1, out: "", err: "fixture unreadable" };
    }
  };
}

export async function runSimulators(): Promise<number> {
  const run = fixtureRunner();
  const tools = run ? () => true : undefined;
  const result = flag("delete-unavailable")
    ? await deleteUnavailableSimulators(flag("confirm"), { run, tools })
    : await listSimulators({ run, tools });
  if (flag("json")) {
    await writeOut(`${JSON.stringify(result)}\n`);
  } else {
    printSimulators(result);
  }
  return simulatorsExitCode(result);
}

function size(bytes: number | null): string {
  return (bytes === null ? "—" : bytesOf(bytes)).padStart(9);
}

function printSimulators(result: SimulatorReport): void {
  say(bold(`\ndustless simulators — ${result.platform}`));
  if (result.status !== "ok") {
    const mark = result.status === "unsupported" ? paint("33", "–") : paint("31", "✖");
    say(`  ${mark} ${result.message ?? result.status}`);
  } else if (!result.deletion || (result.deletion.status === "refused" && result.devices.length > 0)) {
    printDevices(result);
  }
  if (result.deletion) printDeletion(result.deletion);
  say("");
}

function printDevices(result: SimulatorReport): void {
  if (result.devices.length === 0) {
    say(dim("  không có simulator nào bị mất runtime"));
    return;
  }
  for (const device of result.devices) {
    say(`  ${size(device.bytes)}  ${device.name} · ${device.runtime}  ${dim(device.udid)}`);
    if (device.availabilityError) say(`  ${" ".repeat(9)}  ${dim(device.availabilityError)}`);
  }
  say(`  ${bold(`tổng ${result.devices.length} thiết bị · ${bytesOf(result.totalBytes)}`)}`);
}

function mark(status: DeviceOutcome["status"]): string {
  if (status === "deleted") return paint("32", "✔");
  return status === "failed" ? paint("31", "✖") : paint("33", "–");
}

function printDeletion(deletion: NonNullable<SimulatorReport["deletion"]>): void {
  if (deletion.status === "refused") {
    say(`  ${paint("33", "⛔")} ${deletion.detail}`);
    return;
  }
  if (deletion.status === "none") {
    say(`  ${dim(deletion.detail)}`);
    return;
  }
  for (const entry of deletion.outcomes) {
    say(`  ${mark(entry.status)} ${size(entry.bytes)}  ${entry.name} · ${entry.runtime}  ${dim(entry.udid)}`);
    if (entry.detail) say(`  ${" ".repeat(11)}  ${dim(entry.detail)}`);
  }
  if (deletion.status === "failed") say(`  ${paint("31", "✖")} ${deletion.detail}`);
  say(`  ${bold(`đã giải phóng ${bytesOf(deletion.freedBytes)}`)}`);
}
