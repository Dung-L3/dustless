import type { Platform } from "../../types.ts";

export type SimulatorDevice = {
  name: string;
  udid: string;
  runtime: string;
  state: string;
  availabilityError: string | null;
  path: string;
  bytes: number | null;
};

export type SimulatorStatus = "ok" | "unsupported" | "unavailable" | "error";

export type DeviceOutcome = {
  udid: string;
  name: string;
  runtime: string;
  status: "deleted" | "still-present" | "failed";
  bytes: number | null;
  detail: string | null;
};

export type SimulatorDeletion = {
  status: "ran" | "none" | "refused" | "failed";
  reason: string | null;
  detail: string;
  outcomes: DeviceOutcome[];
  freedBytes: number;
};

export type SimulatorReport = {
  platform: Platform;
  status: SimulatorStatus;
  message: string | null;
  devices: SimulatorDevice[];
  totalBytes: number;
  deletion: SimulatorDeletion | null;
};
