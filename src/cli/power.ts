import { writeOut } from "../core/output.ts";
import { platform } from "../core/paths.ts";
import { powerPrivilege, powerStatus, setLowPowerMode, validSudoersUser, type PowerReport } from "../core/power.ts";
import { bold, dim, fail, flag, opt, paint, say } from "./context.ts";

export async function runPower(): Promise<number> {
  if (flag("print-privilege")) return await printPowerPrivilege();

  const mode = opt("low-power-mode");
  if (mode !== undefined && mode !== "on" && mode !== "off") {
    return await fail("--low-power-mode nhận on hoặc off");
  }

  const report = mode === undefined ? await powerStatus() : await setLowPowerMode(mode === "on");
  await printPower(report);
  return report.outcome?.status === "failed" ? 1 : 0;
}

async function printPowerPrivilege(): Promise<number> {
  if (platform !== "mac") {
    return await fail("quy tắc sudoers cho power chỉ áp dụng trên macOS");
  }
  const user = process.env["USER"] ?? "";
  if (!validSudoersUser(user)) {
    return await fail(`không dùng được "${user}" cho quy tắc sudoers`);
  }
  try {
    const privilege = powerPrivilege(user);
    if (flag("json")) {
      await writeOut(`${JSON.stringify(privilege)}\n`);
      return 0;
    }
    await writeOut(privilege.rule);
    return 0;
  } catch (error) {
    return await fail(error instanceof Error ? error.message : String(error));
  }
}

async function printPower(report: PowerReport): Promise<void> {
  if (flag("json")) {
    await writeOut(`${JSON.stringify(report)}\n`);
    return;
  }
  const onBattery = report.onBattery === null ? dim("không rõ") : report.onBattery ? "pin" : "sạc";
  const active = report.lowPowerModeActive === null ? dim("không rõ") : report.lowPowerModeActive ? "bật" : "tắt";
  const battery = report.lowPowerModeBattery === null ? dim("không rõ") : report.lowPowerModeBattery ? "bật" : "tắt";
  say(bold(`\ndustless power — ${report.platform}`));
  say(`  nguồn      ${onBattery}`);
  say(`  Low Power  ${active}`);
  say(`  pin        ${battery}`);
  if (report.outcome) {
    const mark =
      report.outcome.status === "ran" ? paint("32", "✔") : report.outcome.status === "refused" ? paint("33", "⛔") : paint("31", "✖");
    say(`  ${mark} ${report.outcome.detail}`);
  }
  say("");
}
