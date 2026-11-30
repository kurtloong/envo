import { describe, expect, it } from "vitest";
import { createApp } from "../src/index";
import { createTestEnv } from "./helpers/cf-mocks";

function b64(text: string): string {
  return Buffer.from(text, "utf8").toString("base64");
}

function makeAuthKeyB64(label: string): string {
  return Buffer.from(label.padEnd(32, "0").slice(0, 32), "utf8").toString("base64");
}

describe("Envo Cloudflare Workers API", () => {
  it("handles vault init, duplicate rejection, login, and recovery", async () => {
    const app = createApp();
    const { env } = createTestEnv();

    const status1 = await app.request("/api/v1/vault/status", {}, env);
    expect(status1.status).toBe(200);
    expect(await status1.json()).toEqual({ initialized: false });

    const authKey = makeAuthKeyB64("master-auth-key");
    const recAuthKey = makeAuthKeyB64("recovery-auth-key");

    // Wrong setup token fails
    const badInit = await app.request(
      "/api/v1/vault/init",
      {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-Setup-Token": "wrong" },
        body: JSON.stringify({}),
      },
      env,
    );
    expect(badInit.status).toBe(401);

    // Valid init succeeds
    const initRes = await app.request(
      "/api/v1/vault/init",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Setup-Token": "test-setup-secret",
        },
        body: JSON.stringify({
          device_id: "dev-a",
          device_meta_enc: b64("enc-meta-macbook"),
          platform: "macos",
          kdf_params: { m_cost: 65536, t_cost: 3, p_cost: 4 },
          kdf_salt: b64("16bytesalt123456"),
          wrapped_vault_key_kek: b64("wrapped-kek-1"),
          wrapped_vault_key_recovery: b64("wrapped-rec-1"),
          auth_key_b64: authKey,
          recovery_auth_key_b64: recAuthKey,
        }),
      },
      env,
    );
    expect(initRes.status).toBe(201);
    const initJson = (await initRes.json()) as { device_id: string; access_token: string };
    expect(initJson.device_id).toBe("dev-a");
    expect(initJson.access_token.length).toBeGreaterThan(20);

    // Second init must be rejected with 409
    const dupInit = await app.request(
      "/api/v1/vault/init",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Setup-Token": "test-setup-secret",
        },
        body: JSON.stringify({ device_id: "dev-x" }),
      },
      env,
    );
    expect(dupInit.status).toBe(409);

    // Login from Device B
    const loginRes = await app.request(
      "/api/v1/auth/login",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          device_id: "dev-b",
          device_meta_enc: b64("enc-meta-windows"),
          platform: "windows",
          auth_key_b64: authKey,
        }),
      },
      env,
    );
    expect(loginRes.status).toBe(200);
    const loginJson = (await loginRes.json()) as {
      device_id: string;
      access_token: string;
      wrapped_vault_key_kek: string;
    };
    expect(loginJson.device_id).toBe("dev-b");
    expect(loginJson.wrapped_vault_key_kek).toBe(b64("wrapped-kek-1"));

    // Recovery lookup + password reset
    const recRes = await app.request(
      "/api/v1/auth/recover",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          recovery_auth_key_b64: recAuthKey,
        }),
      },
      env,
    );
    expect(recRes.status).toBe(200);
    const recJson = (await recRes.json()) as { wrapped_vault_key_recovery: string };
    expect(recJson.wrapped_vault_key_recovery).toBe(b64("wrapped-rec-1"));
  });

  it("enforces zero-plaintext storage, optimistic locking 409, revision pruning, sync cursor, and device revocation", async () => {
    const app = createApp();
    const { env, db, blobs } = createTestEnv({ MAX_REVISIONS: "3", MAX_BLOB_BYTES: "1024" });

    const authKey = makeAuthKeyB64("master-auth-key");
    const recAuthKey = makeAuthKeyB64("recovery-auth-key");

    const initRes = await app.request(
      "/api/v1/vault/init",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Setup-Token": "test-setup-secret",
        },
        body: JSON.stringify({
          device_id: "dev-a",
          device_meta_enc: "CIPHER_DEV_A",
          platform: "macos",
          kdf_params: { m_cost: 65536, t_cost: 3, p_cost: 4 },
          kdf_salt: b64("16bytesalt123456"),
          wrapped_vault_key_kek: "CIPHER_KEK",
          wrapped_vault_key_recovery: "CIPHER_REC",
          auth_key_b64: authKey,
          recovery_auth_key_b64: recAuthKey,
        }),
      },
      env,
    );
    const { access_token: tokenA } = (await initRes.json()) as { access_token: string };

    const loginB = await app.request(
      "/api/v1/auth/login",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          device_id: "dev-b",
          device_meta_enc: "CIPHER_DEV_B",
          platform: "windows",
          auth_key_b64: authKey,
        }),
      },
      env,
    );
    const { access_token: tokenB } = (await loginB.json()) as { access_token: string };

    // Upsert project with blind index
    const projRes = await app.request(
      "/api/v1/projects/proj-1",
      {
        method: "PUT",
        headers: {
          Authorization: `Bearer ${tokenA}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          remote_hmac: "hmac-github-secret-repo",
          encrypted_meta: "CIPHER_PROJECT_META",
        }),
      },
      env,
    );
    expect(projRes.status).toBe(200);

    // Upload rev 1..4 of an item (max revisions=3 should prune rev 1)
    for (let rev = 0; rev < 4; rev += 1) {
      const fd = new FormData();
      fd.set(
        "meta",
        JSON.stringify({
          project_id: "proj-1",
          item_type: "dotenv",
          path_hmac: "hmac-dotenv",
          encrypted_meta: `CIPHER_META_${rev + 1}`,
          content_hmac: `hmac-content-${rev + 1}`,
          expected_rev: rev,
        }),
      );
      fd.set(
        "blob",
        new Blob([new Uint8Array([1, 2, 3, rev + 1])], { type: "application/octet-stream" }),
      );
      const putRes = await app.request(
        "/api/v1/items/item-1",
        {
          method: "PUT",
          headers: { Authorization: `Bearer ${tokenA}` },
          body: fd,
        },
        env,
      );
      expect(putRes.status).toBe(200);
    }

    // Stale expected_rev must trigger 409 Conflict
    const staleFd = new FormData();
    staleFd.set(
      "meta",
      JSON.stringify({
        project_id: "proj-1",
        item_type: "dotenv",
        path_hmac: "hmac-dotenv",
        encrypted_meta: "CIPHER_META_STALE",
        content_hmac: "hmac-stale",
        expected_rev: 2,
      }),
    );
    staleFd.set("blob", new Blob([new Uint8Array([9, 9])], { type: "application/octet-stream" }));
    const conflictRes = await app.request(
      "/api/v1/items/item-1",
      {
        method: "PUT",
        headers: { Authorization: `Bearer ${tokenB}` },
        body: staleFd,
      },
      env,
    );
    expect(conflictRes.status).toBe(409);

    // Exceeding MAX_BLOB_BYTES must return 413
    const hugeFd = new FormData();
    hugeFd.set(
      "meta",
      JSON.stringify({
        project_id: "proj-1",
        item_type: "file",
        path_hmac: "hmac-huge",
        encrypted_meta: "CIPHER",
        content_hmac: "hmac",
        expected_rev: 0,
      }),
    );
    hugeFd.set("blob", new Blob([new Uint8Array(2048)], { type: "application/octet-stream" }));
    const hugeRes = await app.request(
      "/api/v1/items/item-huge",
      {
        method: "PUT",
        headers: { Authorization: `Bearer ${tokenA}` },
        body: hugeFd,
      },
      env,
    );
    expect(hugeRes.status).toBe(413);

    // Revision history pruned to 3 (revs 4, 3, 2) and rev 1 deleted from R2
    const revsRes = await app.request(
      "/api/v1/items/item-1/revisions",
      { headers: { Authorization: `Bearer ${tokenB}` } },
      env,
    );
    expect(revsRes.status).toBe(200);
    const revsJson = (await revsRes.json()) as { revisions: Array<{ rev: number }> };
    expect(revsJson.revisions.map((r) => r.rev)).toEqual([4, 3, 2]);
    expect(blobs.objects.has("blobs/item-1/rev_1.bin")).toBe(false);
    expect(blobs.objects.has("blobs/item-1/rev_4.bin")).toBe(true);

    // Incremental sync cursor
    const syncRes = await app.request(
      "/api/v1/sync/changes?since=0",
      { headers: { Authorization: `Bearer ${tokenB}` } },
      env,
    );
    expect(syncRes.status).toBe(200);
    const syncJson = (await syncRes.json()) as {
      latest_seq: number;
      projects: Array<{ project_id: string }>;
      items: Array<{ item_id: string; current_rev: number }>;
    };
    expect(syncJson.latest_seq).toBe(5);
    expect(syncJson.projects.length).toBe(1);
    expect(syncJson.items[0].current_rev).toBe(4);

    // Zero-plaintext verification in D1
    const rawProject = db.sqlite
      .prepare("SELECT encrypted_meta FROM projects WHERE project_id = 'proj-1'")
      .get() as { encrypted_meta: string };
    expect(rawProject.encrypted_meta).toBe("CIPHER_PROJECT_META");

    // Revoke Device B -> Device B immediately receives 401 DEVICE_REVOKED
    const revokeRes = await app.request(
      "/api/v1/devices/dev-b/revoke",
      {
        method: "POST",
        headers: { Authorization: `Bearer ${tokenA}` },
      },
      env,
    );
    expect(revokeRes.status).toBe(200);

    const revokedCall = await app.request(
      "/api/v1/sync/changes?since=0",
      { headers: { Authorization: `Bearer ${tokenB}` } },
      env,
    );
    expect(revokedCall.status).toBe(401);
    const revokedJson = (await revokedCall.json()) as { error: { code: string } };
    expect(revokedJson.error.code).toBe("DEVICE_REVOKED");
  });
});
