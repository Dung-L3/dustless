import { describe, expect, test } from "bun:test";
import {
  PMSET,
  POWER_COMMAND_ALLOWLIST,
  POWER_PRIVILEGE_PATH,
  powerPrivilege,
  powerStatus,
  readPower,
  setLowPowerMode,
} from "../src/core/power.ts";
import type { Runner, RunResult } from "../src/core/net/run.ts";

type Call = { cmd: string; args: string[] };

const AC = "Now drawing from 'AC Power'\n";
const BATTERY = "Now drawing from 'Battery Power'\n";
const ACTIVE_ON = "System-wide power settings:\nCurrently in use:\n lowpowermode         1\n";
const ACTIVE_OFF = "System-wide power settings:\nCurrently in use:\n lowpowermode         0\n";
const CUSTOM_ON = "Battery Power:\n lowpowermode         1\nAC Power:\n lowpowermode         0\n";
const CUSTOM_OFF = "Battery Power:\n lowpowermode         0\nAC Power:\n lowpowermode         0\n";

function stub(overrides: Record<string, Partial<RunResult>> = {}) {
  const calls: Call[] = [];
  const run: Runner = async (cmd, args) => {
    calls.push({ cmd, args });
    const preset = overrides[`${cmd} ${args.join(" ")}`];
    return {
      ok: preset?.ok ?? true,
      code: preset?.ok === false ? 1 : preset?.code ?? 0,
      out: preset?.out ?? "",
      err: preset?.err ?? "",
    };
  };
  return { run, calls };
}

const ROOT = () => true;
const USER = () => false;

describe("readPower", () => {
  test("reads the source, the active mode and the battery setting", async () => {
    const { run } = stub({
      [`${PMSET} -g batt`]: { out: BATTERY },
      [`${PMSET} -g`]: { out: ACTIVE_ON },
      [`${PMSET} -g custom`]: { out: CUSTOM_ON },
    });
    expect(await readPower(run, "mac")).toEqual({
      onBattery: true,
      lowPowerModeActive: true,
      lowPowerModeBattery: true,
    });
  });

  test("an AC source is not a battery reading", async () => {
    const { run } = stub({
      [`${PMSET} -g batt`]: { out: AC },
      [`${PMSET} -g`]: { out: ACTIVE_OFF },
      [`${PMSET} -g custom`]: { out: CUSTOM_OFF },
    });
    expect(await readPower(run, "mac")).toEqual({
      onBattery: false,
      lowPowerModeActive: false,
      lowPowerModeBattery: false,
    });
  });

  test("a failed read is null, not a guessed zero", async () => {
    const { run } = stub({
      [`${PMSET} -g batt`]: { ok: false, err: "boom" },
      [`${PMSET} -g`]: { ok: false, err: "boom" },
      [`${PMSET} -g custom`]: { ok: false, err: "boom" },
    });
    expect(await readPower(run, "mac")).toEqual({
      onBattery: null,
      lowPowerModeActive: null,
      lowPowerModeBattery: null,
    });
  });

  test("the battery section is separate from the AC section", async () => {
    const { run } = stub({
      [`${PMSET} -g batt`]: { out: AC },
      [`${PMSET} -g`]: { out: ACTIVE_OFF },
      [`${PMSET} -g custom`]: { out: "Battery Power:\n lowpowermode         1\nAC Power:\n lowpowermode         0\n" },
    });
    const state = await readPower(run, "mac");
    expect(state.lowPowerModeBattery).toBe(true);
    expect(state.lowPowerModeActive).toBe(false);
  });

  test("other platforms have no pmset", async () => {
    const { run, calls } = stub();
    expect(await readPower(run, "linux")).toEqual({
      onBattery: null,
      lowPowerModeActive: null,
      lowPowerModeBattery: null,
    });
    expect(calls).toEqual([]);
  });
});

describe("powerStatus", () => {
  test("only reads, never writes", async () => {
    const { run, calls } = stub({
      [`${PMSET} -g batt`]: { out: AC },
      [`${PMSET} -g`]: { out: ACTIVE_OFF },
      [`${PMSET} -g custom`]: { out: CUSTOM_OFF },
    });
    const report = await powerStatus({ run, platform: "mac" });
    expect(report.changed).toBe(false);
    expect(report.outcome).toBeNull();
    expect(calls.every((call) => call.args[0] === "-g")).toBe(true);
    expect(calls.some((call) => call.cmd === "sudo")).toBe(false);
  });
});

describe("setLowPowerMode", () => {
  test("as root it calls pmset directly and verifies the battery setting", async () => {
    const { run, calls } = stub({
      [`${PMSET} -g batt`]: { out: AC },
      [`${PMSET} -g`]: { out: ACTIVE_OFF },
      [`${PMSET} -g custom`]: { out: CUSTOM_OFF },
    });
    const report = await setLowPowerMode(false, { run, platform: "mac", isRootUser: ROOT });
    expect(report.changed).toBe(true);
    expect(report.outcome?.status).toBe("ran");
    expect(calls[0]).toEqual({ cmd: PMSET, args: ["-b", "lowpowermode", "0"] });
    expect(calls.some((call) => call.cmd === "sudo")).toBe(false);
  });

  test("as a normal user it escalates through the scoped sudo rule", async () => {
    const { run, calls } = stub({
      [`${PMSET} -g batt`]: { out: BATTERY },
      [`${PMSET} -g`]: { out: ACTIVE_OFF },
      [`${PMSET} -g custom`]: { out: CUSTOM_OFF },
    });
    const report = await setLowPowerMode(false, { run, platform: "mac", isRootUser: USER });
    expect(report.changed).toBe(true);
    expect(calls[0]).toEqual({
      cmd: "sudo",
      args: ["-n", PMSET, "-b", "lowpowermode", "0"],
    });
  });

  test("turning it on is not reported as changed until the battery setting says so", async () => {
    const { run } = stub({
      [`${PMSET} -g batt`]: { out: BATTERY },
      [`${PMSET} -g`]: { out: ACTIVE_OFF },
      [`${PMSET} -g custom`]: { out: CUSTOM_OFF },
    });
    const report = await setLowPowerMode(true, { run, platform: "mac", isRootUser: ROOT });
    expect(report.changed).toBe(false);
    expect(report.outcome?.status).toBe("failed");
    expect(report.outcome?.detail).toContain("still off");
  });

  test("a refusal (no sudo rule) is reported, not swallowed", async () => {
    const { run, calls } = stub({
      [`${PMSET} -g batt`]: { out: BATTERY },
      [`${PMSET} -g`]: { out: ACTIVE_ON },
      [`${PMSET} -g custom`]: { out: CUSTOM_ON },
      [`sudo -n ${PMSET} -b lowpowermode 0`]: { ok: false, err: "sudo: a password is required" },
    });
    const report = await setLowPowerMode(false, { run, platform: "mac", isRootUser: USER });
    expect(report.outcome?.status).toBe("refused");
    expect(report.outcome?.detail).toContain("root");
    expect(report.changed).toBe(false);
    expect(calls.some((call) => call.cmd === PMSET && call.args[0] === "-b")).toBe(false);
  });

  test("a stale rule is also a refusal", async () => {
    const { run } = stub({
      [`${PMSET} -g batt`]: { out: BATTERY },
      [`${PMSET} -g`]: { out: ACTIVE_ON },
      [`${PMSET} -g custom`]: { out: CUSTOM_ON },
      [`sudo -n ${PMSET} -b lowpowermode 0`]: {
        ok: false,
        err: "sudo: sorry, user mac is not allowed to execute '/usr/bin/pmset -b lowpowermode 0' as root",
      },
    });
    const report = await setLowPowerMode(false, { run, platform: "mac", isRootUser: USER });
    expect(report.outcome?.status).toBe("refused");
    expect(report.outcome?.detail).not.toContain("not allowed to execute");
  });

  test("a genuine pmset failure is failed", async () => {
    const { run } = stub({
      [`${PMSET} -g batt`]: { out: BATTERY },
      [`${PMSET} -g`]: { out: ACTIVE_ON },
      [`${PMSET} -g custom`]: { out: CUSTOM_ON },
      [`${PMSET} -b lowpowermode 0`]: { ok: false, err: "pmset: operation not permitted" },
    });
    const report = await setLowPowerMode(false, { run, platform: "mac", isRootUser: ROOT });
    expect(report.outcome?.status).toBe("failed");
    expect(report.outcome?.detail).toBe("pmset: operation not permitted");
  });

  test("is not available away from macOS", async () => {
    const { run, calls } = stub();
    const report = await setLowPowerMode(false, { run, platform: "linux", isRootUser: ROOT });
    expect(report.outcome?.status).toBe("not-applicable");
    expect(report.changed).toBe(false);
    expect(calls).toEqual([]);
  });
});

describe("powerPrivilege", () => {
  test("allows exactly the two battery commands and nothing else", () => {
    const privilege = powerPrivilege("mac");
    expect(privilege.path).toBe(POWER_PRIVILEGE_PATH);
    expect(privilege.allowed).toEqual([
      "/usr/bin/pmset -b lowpowermode 0",
      "/usr/bin/pmset -b lowpowermode 1",
    ]);
    expect(privilege.rule).toBe(
      "mac ALL=(root) NOPASSWD: /usr/bin/pmset -b lowpowermode 0, /usr/bin/pmset -b lowpowermode 1\n",
    );
  });

  test("the executable is the one pmset path the allowlist names", () => {
    expect(POWER_COMMAND_ALLOWLIST).toEqual(["/usr/bin/pmset"]);
    expect(PMSET).toBe("/usr/bin/pmset");
  });

  test("a user name that could inject a rule is refused", () => {
    expect(() => powerPrivilege("mac\nroot ALL=(root) NOPASSWD: /bin/sh")).toThrow();
  });

  test("the rule is one line with a trailing newline", () => {
    const rule = powerPrivilege("mac").rule;
    expect(rule.split("\n")).toHaveLength(2);
    expect(rule.endsWith("\n")).toBe(true);
  });
});
