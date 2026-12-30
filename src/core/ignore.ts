import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { join, resolve, sep } from "node:path";
import { exists, expand, HOME, isRedReal } from "./paths.ts";
import { configDir, loadRules } from "./rules.ts";

export type IgnoreEntry = { ruleId: string; path: string };

export function ignorePath(): string {
  return join(configDir(), "ignore.json");
}

export function normalizeIgnorePath(raw: string): string {
  return resolve(expand(raw.trim()));
}

function within(path: string, root: string): boolean {
  return path === root || path.startsWith(root.endsWith(sep) ? root : root + sep);
}

export function isIgnored(entries: readonly IgnoreEntry[], ruleId: string, path: string): boolean {
  const full = resolve(path);
  return entries.some((entry) => entry.ruleId === ruleId && within(full, resolve(entry.path)));
}

function malformed(file: string): Error {
  return new Error(`${file}: phải là một mảng JSON các {ruleId, path} — sửa hoặc xóa file này`);
}

export async function loadIgnores(): Promise<IgnoreEntry[]> {
  const file = ignorePath();
  if (!(await exists(file))) return [];
  let parsed: unknown;
  try {
    parsed = JSON.parse(await readFile(file, "utf8"));
  } catch (err) {
    throw new Error(`${file}: ${(err as Error).message}`);
  }
  if (!Array.isArray(parsed)) throw malformed(file);
  return parsed.map((item) => {
    const entry = (item ?? {}) as Record<string, unknown>;
    if (typeof entry["ruleId"] !== "string" || !entry["ruleId"] || typeof entry["path"] !== "string" || !entry["path"]) throw malformed(file);
    return { ruleId: entry["ruleId"], path: normalizeIgnorePath(entry["path"]) };
  });
}

function order(a: IgnoreEntry, b: IgnoreEntry): number {
  if (a.ruleId !== b.ruleId) return a.ruleId < b.ruleId ? -1 : 1;
  return a.path < b.path ? -1 : a.path > b.path ? 1 : 0;
}

async function save(entries: IgnoreEntry[]): Promise<void> {
  await mkdir(configDir(), { recursive: true });
  const file = ignorePath();
  const temp = `${file}.${process.pid}.tmp`;
  await writeFile(temp, `${JSON.stringify([...entries].sort(order), null, 2)}\n`);
  await rename(temp, file);
}

export function pathRefusal(path: string): string | null {
  const home = resolve(HOME);
  if (!path.startsWith(home.endsWith(sep) ? home : home + sep)) return `đường dẫn phải nằm trong $HOME: ${path}`;
  if (isRedReal(path)) return `đường dẫn nằm trong danh sách đỏ: ${path}`;
  return null;
}

export async function addIgnore(ruleId: string, raw: string): Promise<{ entry: IgnoreEntry; changed: boolean }> {
  if (!(await loadRules()).some((rule) => rule.id === ruleId)) throw new Error(`không có rule "${ruleId}"`);
  const entry = { ruleId, path: normalizeIgnorePath(raw) };
  const refusal = pathRefusal(entry.path);
  if (refusal) throw new Error(refusal);
  const entries = await loadIgnores();
  if (entries.some((other) => other.ruleId === ruleId && other.path === entry.path)) return { entry, changed: false };
  await save([...entries, entry]);
  return { entry, changed: true };
}

export async function removeIgnore(ruleId: string, raw: string): Promise<{ entry: IgnoreEntry; changed: boolean }> {
  const entry = { ruleId, path: normalizeIgnorePath(raw) };
  const entries = await loadIgnores();
  const kept = entries.filter((other) => other.ruleId !== ruleId || other.path !== entry.path);
  if (kept.length === entries.length) return { entry, changed: false };
  await save(kept);
  return { entry, changed: true };
}
