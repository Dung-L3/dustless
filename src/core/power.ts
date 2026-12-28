import type { Platform } from "../types.ts";
import { platform } from "./paths.ts";
import { sudoersPath, sudoersRule } from "./net/privilege.ts";
import { isRoot, systemRun, type Runner } from "./net/run.ts";

export const PMSET = "/usr/bin/pmset";
export const POWER_COMMAND_ALLOWLIST: readonly string[] = [PMSET];
export const POWER_PRIVILEGE_PATH = "/etc/sudoers.d/dustless-power";

export type PowerOutcome = {
  status: "ran" | "refused" | "failed" | "not-applicable";
  detail: string;
};

export type PowerState = {
  onBattery: boolean | null;
  lowPowerModeActive: boolean | null;
  lowPowerModeBattery: boolean | null;
};

export type PowerReport = PowerState & {
  platform: Platform;
  changed: boolean;
  outcome: PowerOutcome | null;
};

export type PowerPrivilege = {
  user: string;
  path: string;
  allowed: string[];
  rule: string;
};

export type PowerOptions = {
  run?: Runner;
  isRootUser?: () => boolean;
  platform?: Platform;
};

const ROOT_HINT =
  "cần quyền root — cài quy tắc sudo giới hạn trong app Dustless, hoặc chạy lại bằng sudo";

export { validSudoersUser } from "./net/privilege.ts";

function readFlag(text: string, key: string): boolean | null {
  const match = new RegExp(`^\\s*${key}\\s+([01])\\s*$`, "m").exec(text);
  return match ? match[1] === "1" : null;
}

function readBatteryFlag(text: string): boolean | null {
  let inBattery = false;
  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (trimmed === "Battery Power:") {
      inBattery = true;
      continue;
    }
    if (inBattery && trimmed.endsWith(":") && !trimmed.startsWith("lowpowermode")) {
      inBattery = false;
    }
    if (inBattery && trimmed.startsWith("lowpowermode")) {
      const value = /^lowpowermode\s+([01])$/.exec(trimmed);
      if (value) return value[1] === "1";
    }
  }
  return null;
}

export async function readPower(run: Runner, p: Platform): Promise<PowerState> {
  if (p !== "mac") {
    return { onBattery: null, lowPowerModeActive: null, lowPowerModeBattery: null };
  }
  const [batt, current, custom] = await Promise.all([
    run(PMSET, ["-g", "batt"]),
    run(PMSET, ["-g"]),
    run(PMSET, ["-g", "custom"]),
  ]);
  const source = batt.ok ? /drawing from '([^']+)'/.exec(batt.out)?.[1] ?? null : null;
  return {
    onBattery: source === null ? null : source.includes("Battery"),
    lowPowerModeActive: current.ok ? readFlag(current.out, "lowpowermode") : null,
    lowPowerModeBattery: custom.ok ? readBatteryFlag(custom.out) : null,
  };
}

export async function powerStatus(opts: PowerOptions = {}): Promise<PowerReport> {
  const run = opts.run ?? systemRun;
  const p = opts.platform ?? platform;
  const state = await readPower(run, p);
  return { platform: p, ...state, changed: false, outcome: null };
}

export async function setLowPowerMode(on: boolean, opts: PowerOptions = {}): Promise<PowerReport> {
  const run = opts.run ?? systemRun;
  const root = opts.isRootUser ?? isRoot;
  const p = opts.platform ?? platform;

  if (p !== "mac") {
    return {
      platform: p,
      onBattery: null,
      lowPowerModeActive: null,
      lowPowerModeBattery: null,
      changed: false,
      outcome: { status: "not-applicable", detail: "Low Power Mode only exists on macOS" },
    };
  }

  const target = on ? "1" : "0";
  const res = root()
    ? await run(PMSET, ["-b", "lowpowermode", target])
    : await run("sudo", ["-n", PMSET, "-b", "lowpowermode", target]);
  const state = await readPower(run, p);
  const changed = state.lowPowerModeBattery === on;
  const base = { platform: p, ...state, changed };

  if (changed) {
    return {
      ...base,
      outcome: {
        status: "ran",
        detail: `Low Power Mode on battery: ${on ? "on" : "off"}`,
      },
    };
  }

  if (!res.ok) {
    const needsConsent = !root() && /password is required|a terminal is required|not allowed to execute/i.test(res.err);
    return {
      ...base,
      outcome: {
        status: needsConsent ? "refused" : "failed",
        detail: needsConsent ? ROOT_HINT : res.err.trim() || "pmset failed",
      },
    };
  }

  const observed =
    state.lowPowerModeBattery === null
      ? "unreadable"
      : state.lowPowerModeBattery
        ? "still on"
        : "still off";
  return {
    ...base,
    outcome: {
      status: "failed",
      detail: `pmset exited 0 but Low Power Mode on battery is ${observed}`,
    },
  };
}

export function powerPrivilege(user: string): PowerPrivilege {
  const path = sudoersPath(PMSET, POWER_COMMAND_ALLOWLIST);
  const allowed = [`${path} -b lowpowermode 0`, `${path} -b lowpowermode 1`];
  return {
    user,
    path: POWER_PRIVILEGE_PATH,
    allowed,
    rule: sudoersRule(user, allowed),
  };
}
