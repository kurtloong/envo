import { Hono } from "hono";
import type {
  ItemDto,
  ProjectDto,
  SyncChangesResponse,
  SyncEventDto,
} from "@envo/protocol";
import { requireAuth } from "../services/auth";
import type { AppContext } from "../types";

export function syncRoutes() {
  const app = new Hono<AppContext>();
  app.use("*", requireAuth);

  app.get("/changes", async (c) => {
    const since = Math.max(0, Number(c.req.query("since") ?? "0") || 0);
    const limitRaw = Number(c.req.query("limit") ?? "200") || 200;
    const limit = Math.min(500, Math.max(1, limitRaw));

    const eventsRes = await c.env.DB.prepare(
      `SELECT seq, entity_type, entity_id, action, rev, device_id, created_at
       FROM sync_events
       WHERE seq > ?
       ORDER BY seq ASC
       LIMIT ?`,
    )
      .bind(since, limit + 1)
      .all<SyncEventDto>();

    const allRows = eventsRes.results ?? [];
    const hasMore = allRows.length > limit;
    const events = hasMore ? allRows.slice(0, limit) : allRows;
    const latestSeq = events.length > 0 ? events[events.length - 1].seq : since;

    const projectIds = Array.from(
      new Set(events.filter((e) => e.entity_type === "project").map((e) => e.entity_id)),
    );
    const itemIds = Array.from(
      new Set(events.filter((e) => e.entity_type === "item").map((e) => e.entity_id)),
    );

    let projects: ProjectDto[] = [];
    if (projectIds.length > 0) {
      const placeholders = projectIds.map(() => "?").join(", ");
      const res = await c.env.DB.prepare(
        `SELECT project_id, remote_hmac, encrypted_meta, updated_at, deleted_at
         FROM projects WHERE project_id IN (${placeholders})`,
      )
        .bind(...projectIds)
        .all<ProjectDto>();
      projects = res.results ?? [];
    }

    let items: ItemDto[] = [];
    if (itemIds.length > 0) {
      const placeholders = itemIds.map(() => "?").join(", ");
      const res = await c.env.DB.prepare(
        `SELECT item_id, project_id, item_type, path_hmac, encrypted_meta, current_rev,
                content_hmac, updated_by_device_id, updated_at, deleted_at
         FROM items WHERE item_id IN (${placeholders})`,
      )
        .bind(...itemIds)
        .all<ItemDto>();
      items = res.results ?? [];
    }

    const resp: SyncChangesResponse = {
      latest_seq: latestSeq,
      has_more: hasMore,
      events,
      projects,
      items,
    };

    return c.json(resp);
  });

  return app;
}
