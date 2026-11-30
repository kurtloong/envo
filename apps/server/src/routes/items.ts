import { Hono } from "hono";
import {
  ERROR_CODES,
  type ItemDto,
  type ItemRevisionDto,
  type ItemUpsertMeta,
} from "@envo/protocol";
import {
  apiError,
  getMaxBlobBytes,
  getMaxRevisions,
  nowUnixMs,
  type AppContext,
} from "../types";
import { requireAuth } from "../services/auth";

export function itemRoutes() {
  const app = new Hono<AppContext>();
  app.use("*", requireAuth);

  app.get("/", async (c) => {
    const projectId = c.req.query("project_id");
    const rows = projectId
      ? await c.env.DB.prepare(
          `SELECT item_id, project_id, item_type, path_hmac, encrypted_meta, current_rev,
                  content_hmac, updated_by_device_id, updated_at, deleted_at
           FROM items WHERE project_id = ? ORDER BY updated_at DESC`,
        )
          .bind(projectId)
          .all<ItemDto>()
      : await c.env.DB.prepare(
          `SELECT item_id, project_id, item_type, path_hmac, encrypted_meta, current_rev,
                  content_hmac, updated_by_device_id, updated_at, deleted_at
           FROM items ORDER BY updated_at DESC`,
        ).all<ItemDto>();

    return c.json({ items: rows.results ?? [] });
  });

  app.put("/:id", async (c) => {
    const itemId = c.req.param("id");
    const actor = c.get("device");
    const form = await c.req.formData();

    const metaField = form.get("meta");
    const blobField = form.get("blob");
    if (typeof metaField !== "string" || !blobField || typeof blobField === "string") {
      return apiError(c, 400, ERROR_CODES.BAD_REQUEST, "Expected multipart fields 'meta' and 'blob'");
    }

    let meta: ItemUpsertMeta;
    try {
      meta = JSON.parse(metaField) as ItemUpsertMeta;
    } catch {
      return apiError(c, 400, ERROR_CODES.BAD_REQUEST, "Invalid JSON in 'meta'");
    }

    if (!meta.item_type || !meta.path_hmac || !meta.encrypted_meta || !meta.content_hmac) {
      return apiError(c, 400, ERROR_CODES.BAD_REQUEST, "Missing required fields in 'meta'");
    }

    const maxBytes = getMaxBlobBytes(c.env);
    if (blobField.size > maxBytes) {
      return apiError(
        c,
        413,
        ERROR_CODES.PAYLOAD_TOO_LARGE,
        `Encrypted blob exceeds maximum allowed size (${maxBytes} bytes)`,
      );
    }

    const revision = () => c.env.DB.prepare(
      "SELECT current_rev, content_hmac FROM items WHERE item_id = ?",
    ).bind(itemId).first<Pick<ItemDto, "current_rev" | "content_hmac">>();
    const conflict = (row: Awaited<ReturnType<typeof revision>>) =>
      apiError(c, 409, ERROR_CODES.CONFLICT, "Revision conflict", {
        item_id: itemId,
        expected_rev: meta.expected_rev,
        current_rev: row?.current_rev ?? 0,
        content_hmac: row?.content_hmac ?? null,
      });
    const existing = await revision();
    const currentRev = existing?.current_rev ?? 0;
    if (meta.expected_rev !== currentRev) return conflict(existing);

    // Uploads racing for the same revision must never overwrite each other's bytes.
    const newRev = currentRev + 1;
    const r2Key = `blobs/${itemId}/rev_${newRev}_${crypto.randomUUID()}.bin`;
    await c.env.BLOBS.put(r2Key, await blobField.arrayBuffer(), {
      httpMetadata: { contentType: "application/octet-stream" },
    });

    const now = nowUnixMs();
    const [updated] = await c.env.DB.batch([
      c.env.DB.prepare(
        `INSERT INTO items (
          item_id, project_id, item_type, path_hmac, encrypted_meta,
          current_rev, content_hmac, r2_key, updated_by_device_id, updated_at, deleted_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL)
        ON CONFLICT(item_id) DO UPDATE SET
          project_id = excluded.project_id,
          item_type = excluded.item_type,
          path_hmac = excluded.path_hmac,
          encrypted_meta = excluded.encrypted_meta,
          current_rev = excluded.current_rev,
          content_hmac = excluded.content_hmac,
          r2_key = excluded.r2_key,
          updated_by_device_id = excluded.updated_by_device_id,
          updated_at = excluded.updated_at,
          deleted_at = NULL
        WHERE items.current_rev = ?`,
      ).bind(
        itemId,
        meta.project_id ?? null,
        meta.item_type,
        meta.path_hmac,
        meta.encrypted_meta,
        newRev,
        meta.content_hmac,
        r2Key,
        actor.device_id,
        now,
        currentRev,
      ),
      c.env.DB.prepare(
        `INSERT INTO item_revisions (item_id, rev, r2_key, size_bytes, updated_by_device_id, created_at)
         SELECT item_id, current_rev, r2_key, ?, updated_by_device_id, updated_at FROM items
         WHERE item_id = ? AND r2_key = ?`,
      ).bind(blobField.size, itemId, r2Key),
      c.env.DB.prepare(
        `INSERT INTO sync_events (entity_type, entity_id, action, rev, device_id, created_at)
         SELECT 'item', item_id, 'upsert', current_rev, updated_by_device_id, updated_at FROM items
         WHERE item_id = ? AND r2_key = ?`,
      ).bind(itemId, r2Key),
    ]);

    if (!updated.meta.changes) {
      await c.env.BLOBS.delete(r2Key);
      return conflict(await revision());
    }

    // Prune older revisions beyond retention limit
    const maxRevs = getMaxRevisions(c.env);
    const staleRevs = await c.env.DB.prepare(
      `SELECT rev, r2_key FROM item_revisions
       WHERE item_id = ?
       ORDER BY rev DESC
       LIMIT -1 OFFSET ?`,
    )
      .bind(itemId, maxRevs)
      .all<{ rev: number; r2_key: string }>();

    if (staleRevs.results && staleRevs.results.length > 0) {
      const cutoffRev = staleRevs.results[0].rev;
      await c.env.DB.prepare("DELETE FROM item_revisions WHERE item_id = ? AND rev <= ?")
        .bind(itemId, cutoffRev)
        .run();
      await Promise.all(staleRevs.results.map((r) => c.env.BLOBS.delete(r.r2_key)));
    }

    const dto: ItemDto = {
      item_id: itemId,
      project_id: meta.project_id ?? null,
      item_type: meta.item_type,
      path_hmac: meta.path_hmac,
      encrypted_meta: meta.encrypted_meta,
      current_rev: newRev,
      content_hmac: meta.content_hmac,
      updated_by_device_id: actor.device_id,
      updated_at: now,
      deleted_at: null,
    };

    return c.json(dto);
  });

  app.delete("/:id", async (c) => {
    const itemId = c.req.param("id");
    const actor = c.get("device");
    const now = nowUnixMs();
    const [, , revisions] = await c.env.DB.batch<{ current_rev: number }>([
      c.env.DB.prepare(
        `UPDATE items SET current_rev = current_rev + 1, deleted_at = ?,
         updated_by_device_id = ?, updated_at = ? WHERE item_id = ?`,
      ).bind(now, actor.device_id, now, itemId),
      c.env.DB.prepare(
        `INSERT INTO sync_events (entity_type, entity_id, action, rev, device_id, created_at)
         SELECT 'item', item_id, 'delete', current_rev, updated_by_device_id, updated_at
         FROM items WHERE item_id = ?`,
      ).bind(itemId),
      c.env.DB.prepare("SELECT current_rev FROM items WHERE item_id = ?").bind(itemId),
    ]);
    const row = revisions.results[0];
    if (!row) return apiError(c, 404, ERROR_CODES.NOT_FOUND, "Item not found");
    return c.json({ ok: true, item_id: itemId, current_rev: row.current_rev, deleted_at: now });
  });

  app.get("/:id/blob", async (c) => {
    const itemId = c.req.param("id");
    const revQuery = c.req.query("rev");

    let targetRev: number;
    let r2Key: string;

    if (revQuery !== undefined) {
      const parsedRev = Number(revQuery);
      if (!Number.isInteger(parsedRev) || parsedRev <= 0) {
        return apiError(c, 400, ERROR_CODES.BAD_REQUEST, "Invalid rev parameter");
      }
      const revRow = await c.env.DB.prepare(
        "SELECT rev, r2_key FROM item_revisions WHERE item_id = ? AND rev = ?",
      )
        .bind(itemId, parsedRev)
        .first<{ rev: number; r2_key: string }>();
      if (!revRow) {
        return apiError(c, 404, ERROR_CODES.NOT_FOUND, "Revision not found");
      }
      targetRev = revRow.rev;
      r2Key = revRow.r2_key;
    } else {
      const itemRow = await c.env.DB.prepare(
        "SELECT current_rev, r2_key, deleted_at FROM items WHERE item_id = ?",
      )
        .bind(itemId)
        .first<{ current_rev: number; r2_key: string; deleted_at: number | null }>();
      if (!itemRow || itemRow.deleted_at !== null) {
        return apiError(c, 404, ERROR_CODES.NOT_FOUND, "Item blob not found");
      }
      targetRev = itemRow.current_rev;
      r2Key = itemRow.r2_key;
    }

    const obj = await c.env.BLOBS.get(r2Key);
    if (!obj) {
      return apiError(c, 404, ERROR_CODES.NOT_FOUND, "Encrypted blob missing from storage");
    }

    const data = await obj.arrayBuffer();
    return new Response(data, {
      status: 200,
      headers: {
        "Content-Type": "application/octet-stream",
        "X-Envo-Rev": String(targetRev),
      },
    });
  });

  app.get("/:id/revisions", async (c) => {
    const itemId = c.req.param("id");
    const rows = await c.env.DB.prepare(
      `SELECT item_id, rev, size_bytes, updated_by_device_id, created_at
       FROM item_revisions
       WHERE item_id = ?
       ORDER BY rev DESC`,
    )
      .bind(itemId)
      .all<ItemRevisionDto>();

    return c.json({ revisions: rows.results ?? [] });
  });

  return app;
}
