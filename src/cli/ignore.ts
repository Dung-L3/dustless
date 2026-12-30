import { addIgnore, ignorePath, loadIgnores, removeIgnore } from "../core/ignore.ts";
import { writeOut } from "../core/output.ts";
import { loadRules } from "../core/rules.ts";
import { SCHEMA_VERSION } from "../types.ts";
import { flag, say } from "./context.ts";

async function emit(value: Record<string, unknown>): Promise<void> {
  await writeOut(`${JSON.stringify({ schemaVersion: SCHEMA_VERSION, ...value })}\n`);
}

export async function runIgnore(sub: string, rest: string[]): Promise<number> {
  if (sub === "list") {
    if (rest.length) throw new Error("dùng: dustless ignore list");
    const rules = await loadRules();
    const entries = (await loadIgnores()).map((entry) => ({
      ruleId: entry.ruleId,
      path: entry.path,
      desc: rules.find((rule) => rule.id === entry.ruleId)?.desc ?? null,
    }));
    if (flag("json")) {
      await emit({ entries });
      return 0;
    }
    if (!entries.length) {
      say("Danh sách bỏ qua trống.");
      return 0;
    }
    for (const entry of entries) say(`${entry.ruleId.padEnd(26)} ${entry.path}`);
    say(`\n${entries.length} mục · nguồn: ${ignorePath()}`);
    return 0;
  }
  if (sub === "add" || sub === "remove") {
    const [ruleId, path, ...extra] = rest;
    if (!ruleId || !path || extra.length) throw new Error(`dùng: dustless ignore ${sub} <rule-id> <path>`);
    const { entry, changed } = await (sub === "add" ? addIgnore(ruleId, path) : removeIgnore(ruleId, path));
    if (flag("json")) {
      await emit({ changed, entry });
      return 0;
    }
    const where = `${entry.ruleId} ở ${entry.path}`;
    if (sub === "add") say(changed ? `đã bỏ qua ${where}` : `đã có sẵn trong danh sách bỏ qua: ${where}`);
    else say(changed ? `đã gỡ khỏi danh sách bỏ qua: ${where}` : `không có trong danh sách bỏ qua: ${where}`);
    return 0;
  }
  throw new Error(`ignore: lệnh con không hợp lệ "${sub}"`);
}
