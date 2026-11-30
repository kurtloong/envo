import type { MiddlewareHandler } from "hono";
import { ERROR_CODES } from "@envo/protocol";
import { apiError, nowUnixMs, type AppContext } from "../types";
import { sha256Hex } from "./crypto";

interface DeviceRow {
  device_id: string;
  platform: string;
  last_seen_at: number;
  revoked_at: number | null;
}

export const requireAuth: MiddlewareHandler<AppContext> = async (c, next) => {
  const authHeader = c.req.header("Authorization");
  if (!authHeader || !authHeader.startsWith("Bearer ")) {
    return apiError(c, 401, ERROR_CODES.UNAUTHORIZED, "Missing or invalid Authorization header");
  }
  const token = authHeader.slice("Bearer ".length).trim();
  if (!token) {
    return apiError(c, 401, ERROR_CODES.UNAUTHORIZED, "Empty bearer token");
  }

  const tokenHash = await sha256Hex(token);
  const row = await c.env.DB.prepare(
    "SELECT device_id, platform, last_seen_at, revoked_at FROM devices WHERE token_hash = ? LIMIT 1",
  )
    .bind(tokenHash)
    .first<DeviceRow>();

  if (!row) {
    return apiError(c, 401, ERROR_CODES.UNAUTHORIZED, "Invalid device token");
  }

  if (row.revoked_at !== null) {
    return apiError(c, 401, ERROR_CODES.DEVICE_REVOKED, "This device has been revoked");
  }

  const now = nowUnixMs();
  if (now - row.last_seen_at > 60_000) {
    await c.env.DB.prepare("UPDATE devices SET last_seen_at = ? WHERE device_id = ?")
      .bind(now, row.device_id)
      .run();
  }

  c.set("device", {
    device_id: row.device_id,
    platform: row.platform,
    last_seen_at: row.last_seen_at,
  });

  await next();
};
