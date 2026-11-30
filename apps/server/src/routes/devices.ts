import { Hono } from "hono";
import { ERROR_CODES, type DeviceDto } from "@envo/protocol";
import { apiError, nowUnixMs, type AppContext } from "../types";
import { requireAuth } from "../services/auth";

export function deviceRoutes() {
  const app = new Hono<AppContext>();
  app.use("*", requireAuth);

  app.get("/", async (c) => {
    const rows = await c.env.DB.prepare(
      `SELECT device_id, device_meta_enc, platform, created_at, last_seen_at, revoked_at
       FROM devices
       ORDER BY created_at DESC`,
    ).all<DeviceDto>();

    return c.json({ devices: rows.results ?? [] });
  });

  app.post("/:id/revoke", async (c) => {
    const targetId = c.req.param("id");
    const actor = c.get("device");
    const existing = await c.env.DB.prepare(
      "SELECT device_id, revoked_at FROM devices WHERE device_id = ?",
    )
      .bind(targetId)
      .first<{ device_id: string; revoked_at: number | null }>();

    if (!existing) {
      return apiError(c, 404, ERROR_CODES.NOT_FOUND, "Device not found");
    }

    const now = nowUnixMs();
    await c.env.DB.batch([
      c.env.DB.prepare("UPDATE devices SET revoked_at = COALESCE(revoked_at, ?) WHERE device_id = ?")
        .bind(now, targetId),
      c.env.DB.prepare(
        `INSERT INTO sync_events (entity_type, entity_id, action, rev, device_id, created_at)
         VALUES ('device', ?, 'revoke', NULL, ?, ?)`,
      ).bind(targetId, actor.device_id, now),
    ]);

    return c.json({ ok: true, device_id: targetId, revoked_at: existing.revoked_at ?? now });
  });

  return app;
}
