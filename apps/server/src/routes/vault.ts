import { Hono } from "hono";
import {
  ERROR_CODES,
  type KdfParamsDto,
  type VaultInitRequest,
  type VaultPasswordUpdateRequest,
  type VaultStatusResponse,
} from "@envo/protocol";
import { apiError, nowUnixMs, type AppContext } from "../types";
import { requireAuth } from "../services/auth";
import {
  generateAccessToken,
  hashAuthSecret,
  sha256Hex,
  timingSafeEqualStr,
  verifyAuthSecret,
} from "../services/crypto";

interface VaultRow {
  id: number;
  kdf_params: string;
  kdf_salt: string;
  wrapped_vault_key_kek: string;
  wrapped_vault_key_recovery: string;
  auth_salt: string;
  auth_verifier: string;
  recovery_auth_salt: string;
  recovery_auth_verifier: string;
  key_epoch: number;
}

export function vaultRoutes() {
  const app = new Hono<AppContext>();

  app.get("/status", async (c) => {
    const row = await c.env.DB.prepare(
      "SELECT kdf_params, kdf_salt, key_epoch FROM vault WHERE id = 1",
    ).first<Pick<VaultRow, "kdf_params" | "kdf_salt" | "key_epoch">>();

    if (!row) {
      const resp: VaultStatusResponse = { initialized: false };
      return c.json(resp);
    }

    const resp: VaultStatusResponse = {
      initialized: true,
      kdf_params: JSON.parse(row.kdf_params) as KdfParamsDto,
      kdf_salt: row.kdf_salt,
      key_epoch: row.key_epoch,
    };
    return c.json(resp);
  });

  app.post("/init", async (c) => {
    const expectedSetup = c.env.SETUP_TOKEN;
    if (!expectedSetup) {
      return apiError(
        c,
        500,
        ERROR_CODES.BAD_REQUEST,
        "Server SETUP_TOKEN secret is not configured",
      );
    }
    const providedSetup = c.req.header("X-Setup-Token") ?? "";
    if (!timingSafeEqualStr(providedSetup, expectedSetup)) {
      return apiError(c, 401, ERROR_CODES.INVALID_SETUP_TOKEN, "Invalid setup token");
    }

    const existing = await c.env.DB.prepare("SELECT id FROM vault WHERE id = 1").first();
    if (existing) {
      return apiError(
        c,
        409,
        ERROR_CODES.VAULT_ALREADY_INITIALIZED,
        "Vault is already initialized",
      );
    }

    const body = await c.req.json<VaultInitRequest>();
    if (
      !body.device_id ||
      !body.device_meta_enc ||
      !body.kdf_salt ||
      !body.wrapped_vault_key_kek ||
      !body.wrapped_vault_key_recovery ||
      !body.auth_key_b64 ||
      !body.recovery_auth_key_b64
    ) {
      return apiError(c, 400, ERROR_CODES.BAD_REQUEST, "Missing required fields");
    }

    const now = nowUnixMs();
    const authHashed = await hashAuthSecret(body.auth_key_b64);
    const recoveryHashed = await hashAuthSecret(body.recovery_auth_key_b64);
    const accessToken = generateAccessToken();
    const tokenHash = await sha256Hex(accessToken);
    const keyEpoch = 1;

    await c.env.DB.batch([
      c.env.DB.prepare(
        `INSERT INTO vault (
          id, kdf_params, kdf_salt, wrapped_vault_key_kek, wrapped_vault_key_recovery,
          auth_salt, auth_verifier, recovery_auth_salt, recovery_auth_verifier,
          key_epoch, created_at, updated_at
        ) VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        JSON.stringify(body.kdf_params),
        body.kdf_salt,
        body.wrapped_vault_key_kek,
        body.wrapped_vault_key_recovery,
        authHashed.saltB64,
        authHashed.verifierB64,
        recoveryHashed.saltB64,
        recoveryHashed.verifierB64,
        keyEpoch,
        now,
        now,
      ),
      c.env.DB.prepare(
        `INSERT INTO devices (
          device_id, device_meta_enc, platform, token_hash, created_at, last_seen_at, revoked_at
        ) VALUES (?, ?, ?, ?, ?, ?, NULL)`,
      ).bind(body.device_id, body.device_meta_enc, body.platform, tokenHash, now, now),
    ]);

    return c.json(
      {
        device_id: body.device_id,
        access_token: accessToken,
        key_epoch: keyEpoch,
      },
      201,
    );
  });

  app.put("/password", requireAuth, async (c) => {
    const body = await c.req.json<VaultPasswordUpdateRequest>();
    const vault = await c.env.DB.prepare(
      "SELECT auth_salt, auth_verifier, key_epoch FROM vault WHERE id = 1",
    ).first<Pick<VaultRow, "auth_salt" | "auth_verifier" | "key_epoch">>();

    if (!vault) {
      return apiError(c, 404, ERROR_CODES.VAULT_NOT_INITIALIZED, "Vault not initialized");
    }

    const ok = await verifyAuthSecret(
      body.current_auth_key_b64,
      vault.auth_salt,
      vault.auth_verifier,
    );
    if (!ok) {
      return apiError(c, 401, ERROR_CODES.INVALID_CREDENTIALS, "Current password is incorrect");
    }

    const newAuth = await hashAuthSecret(body.new_auth_key_b64);
    const nextEpoch = body.key_epoch ?? vault.key_epoch;
    const now = nowUnixMs();
    const device = c.get("device");

    await c.env.DB.batch([
      c.env.DB.prepare(
        `UPDATE vault SET
          kdf_params = ?,
          kdf_salt = ?,
          wrapped_vault_key_kek = ?,
          auth_salt = ?,
          auth_verifier = ?,
          key_epoch = ?,
          updated_at = ?
        WHERE id = 1`,
      ).bind(
        JSON.stringify(body.new_kdf_params),
        body.new_kdf_salt,
        body.new_wrapped_vault_key_kek,
        newAuth.saltB64,
        newAuth.verifierB64,
        nextEpoch,
        now,
      ),
      c.env.DB.prepare(
        `INSERT INTO sync_events (entity_type, entity_id, action, rev, device_id, created_at)
         VALUES ('vault', '1', 'password_update', ?, ?, ?)`,
      ).bind(nextEpoch, device.device_id, now),
    ]);

    return c.json({ ok: true, key_epoch: nextEpoch });
  });

  return app;
}
