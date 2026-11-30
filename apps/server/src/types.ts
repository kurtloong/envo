import type { Context } from "hono";
import type { ContentfulStatusCode } from "hono/utils/http-status";
import type { ApiErrorResponse } from "@envo/protocol";

export interface Env {
  DB: D1Database;
  BLOBS: R2Bucket;
  SETUP_TOKEN?: string;
  MAX_BLOB_BYTES?: string;
  MAX_REVISIONS?: string;
}

export interface AuthDevice {
  device_id: string;
  platform: string;
  last_seen_at: number;
}

export interface AppVariables {
  device: AuthDevice;
}

export type AppContext = {
  Bindings: Env;
  Variables: AppVariables;
};

export function apiError(
  c: Context<AppContext>,
  status: ContentfulStatusCode,
  code: string,
  message: string,
  details?: unknown,
) {
  const body: ApiErrorResponse = {
    error: {
      code,
      message,
      ...(details !== undefined ? { details } : {}),
    },
  };
  return c.json(body, status);
}

export function nowUnixMs(): number {
  return Date.now();
}

export function getMaxBlobBytes(env: Env): number {
  const parsed = Number(env.MAX_BLOB_BYTES ?? 10_485_760);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 10_485_760;
}

export function getMaxRevisions(env: Env): number {
  const parsed = Number(env.MAX_REVISIONS ?? 50);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 50;
}
