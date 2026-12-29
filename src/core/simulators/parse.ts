import type { SimulatorDevice } from "./types.ts";

export type ParsedDevice = Pick<SimulatorDevice, "name" | "udid" | "runtime" | "state" | "availabilityError">;

const UDID = /^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$/;

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

export function parseUnavailable(output: string): ParsedDevice[] | null {
  let body: unknown;
  try {
    body = JSON.parse(output);
  } catch {
    return null;
  }
  if (!isObject(body) || !isObject(body["devices"])) return null;
  const found: ParsedDevice[] = [];
  for (const [runtime, list] of Object.entries(body["devices"])) {
    if (!Array.isArray(list)) return null;
    for (const entry of list) {
      if (!isObject(entry) || entry["isAvailable"] !== false) continue;
      const udid = entry["udid"];
      if (typeof udid !== "string" || !UDID.test(udid)) continue;
      const why = text(entry["availabilityError"]).trim();
      found.push({ name: text(entry["name"]), udid, runtime, state: text(entry["state"]), availabilityError: why === "" ? null : why });
    }
  }
  return found;
}
