import { Hono } from "hono";
import { ERROR_CODES, type ProjectDto, type ProjectUpsertRequest } from "@envo/protocol";
import { apiError, nowUnixMs, type AppContext } from "../types";
import { requireAuth } from "../services/auth";

export function projectRoutes() {
  const app = new Hono<AppContext>();
  app.use("*", requireAuth);

  app.get("/", async (c) => {
    const rows = await c.env.DB.prepare(
      `SELECT project_id, remote_hmac, encrypted_meta, updated_at, deleted_at
       FROM projects
       ORDER BY updated_at DESC`,
    ).all<ProjectDto>();

    return c.json({ projects: rows.results ?? [] });
  });

  app.put("/:id", async (c) => {
    const projectId = c.req.param("id");
    const body = await c.req.json<ProjectUpsertRequest>();
    if (!body.encrypted_meta) {
      return apiError(c, 400, ERROR_CODES.BAD_REQUEST, "Missing encrypted_meta");
    }

    const now = nowUnixMs();
    const actor = c.get("device");

    await c.env.DB.batch([
      c.env.DB.prepare(
        `INSERT INTO projects (project_id, remote_hmac, encrypted_meta, updated_at, deleted_at)
         VALUES (?, ?, ?, ?, NULL)
         ON CONFLICT(project_id) DO UPDATE SET
           remote_hmac = excluded.remote_hmac,
           encrypted_meta = excluded.encrypted_meta,
           updated_at = excluded.updated_at,
           deleted_at = NULL`,
      ).bind(projectId, body.remote_hmac ?? null, body.encrypted_meta, now),
      c.env.DB.prepare(
        `INSERT INTO sync_events (entity_type, entity_id, action, rev, device_id, created_at)
         VALUES ('project', ?, 'upsert', NULL, ?, ?)`,
      ).bind(projectId, actor.device_id, now),
    ]);

    const saved: ProjectDto = {
      project_id: projectId,
      remote_hmac: body.remote_hmac ?? null,
      encrypted_meta: body.encrypted_meta,
      updated_at: now,
      deleted_at: null,
    };
    return c.json(saved);
  });

  app.delete("/:id", async (c) => {
    const projectId = c.req.param("id");
    const actor = c.get("device");
    const now = nowUnixMs();

    const existing = await c.env.DB.prepare("SELECT project_id FROM projects WHERE project_id = ?")
      .bind(projectId)
      .first();
    if (!existing) {
      return apiError(c, 404, ERROR_CODES.NOT_FOUND, "Project not found");
    }

    await c.env.DB.batch([
      c.env.DB.prepare("UPDATE projects SET deleted_at = ?, updated_at = ? WHERE project_id = ?")
        .bind(now, now, projectId),
      c.env.DB.prepare(
        `INSERT INTO sync_events (entity_type, entity_id, action, rev, device_id, created_at)
         VALUES ('project', ?, 'delete', NULL, ?, ?)`,
      ).bind(projectId, actor.device_id, now),
    ]);

    return c.json({ ok: true, project_id: projectId, deleted_at: now });
  });

  return app;
}
