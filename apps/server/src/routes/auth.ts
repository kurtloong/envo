import { Hono } from "hono";
import {
  ERROR_CODES,
  type AuthLoginRequest,
  type AuthLoginResponse,
  type AuthRecoverRequest,
  type AuthRecoverResponse,
  type KdfParamsDto,
} from "@envo/protocol";
import { apiError, nowUnixMs, type AppContext } from "../types";
import {
  generateAccessToken,
  hashAuthSecret,
  sha256Hex,
  verifyAuthSecret,
} from "../services/crypto";

interface VaultAuthRow {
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

export function authRoutes() {
  const app = new Hono<AppContext>();

  app.post("/login", async (c) => {
    const body = await c.req.json<AuthLoginRequest>();
    if (!body.device_id || !body.device_meta_enc || !body.auth_key_b64) {
      return apiError(c, 400, ERROR_CODES.BAD_REQUEST, "Missing login fields");
    }

    const vault = await c.env.DB.prepare(
      `SELECT kdf_params, kdf_salt, wrapped_vault_key_kek, wrapped_vault_key_recovery,
              auth_salt, auth_verifier, key_epoch
       FROM vault WHERE id = 1`,
    ).first<VaultAuthRow>();

    if (!vault) {
      return apiError(c, 404, ERROR_CODES.VAULT_NOT_INITIALIZED, "Vault is not initialized");
    }

    const valid = await verifyAuthSecret(body.auth_key_b64, vault.auth_salt, vault.auth_verifier);
    if (!valid) {
      return apiError(c, 401, ERROR_CODES.INVALID_CREDENTIALS, "Invalid master password");
    }

    const accessToken = generateAccessToken();
    const tokenHash = await sha256Hex(accessToken);
    const now = nowUnixMs();

    await c.env.DB.prepare(
      `INSERT INTO devices (
        device_id, device_meta_enc, platform, token_hash, created_at, last_seen_at, revoked_at
      ) VALUES (?, ?, ?, ?, ?, ?, NULL)
      ON CONFLICT(device_id) DO UPDATE SET
        device_meta_enc = excluded.device_meta_enc,
        platform = excluded.platform,
        token_hash = excluded.token_hash,
        last_seen_at = excluded.last_seen_at,
        revoked_at = NULL`,
    )
      .bind(body.device_id, body.device_meta_enc, body.platform, tokenHash, now, now)
      .run();

    const resp: AuthLoginResponse = {
      device_id: body.device_id,
      access_token: accessToken,
      kdf_params: JSON.parse(vault.kdf_params) as KdfParamsDto,
      kdf_salt: vault.kdf_salt,
      wrapped_vault_key_kek: vault.wrapped_vault_key_kek,
      wrapped_vault_key_recovery: vault.wrapped_vault_key_recovery,
      key_epoch: vault.key_epoch,
    };

    return c.json(resp);
  });

  app.post("/recover", async (c) => {
    const body = await c.req.json<AuthRecoverRequest>();
    if (!body.recovery_auth_key_b64) {
      return apiError(c, 400, ERROR_CODES.BAD_REQUEST, "Missing recovery_auth_key_b64");
    }

    const vault = await c.env.DB.prepare(
      `SELECT wrapped_vault_key_recovery, recovery_auth_salt, recovery_auth_verifier, key_epoch
       FROM vault WHERE id = 1`,
    ).first<
      Pick<
        VaultAuthRow,
        "wrapped_vault_key_recovery" | "recovery_auth_salt" | "recovery_auth_verifier" | "key_epoch"
      >
    >();

    if (!vault) {
      return apiError(c, 404, ERROR_CODES.VAULT_NOT_INITIALIZED, "Vault is not initialized");
    }

    const valid = await verifyAuthSecret(
      body.recovery_auth_key_b64,
      vault.recovery_auth_salt,
      vault.recovery_auth_verifier,
    );
    if (!valid) {
      return apiError(c, 401, ERROR_CODES.INVALID_CREDENTIALS, "Invalid recovery key");
    }

    const resp: AuthRecoverResponse = {
      wrapped_vault_key_recovery: vault.wrapped_vault_key_recovery,
      key_epoch: vault.key_epoch,
    };

    // Optional step-2 atomic reset + device registration
    if (
      body.new_auth_key_b64 &&
      body.new_kdf_params &&
      body.new_kdf_salt &&
      body.new_wrapped_vault_key_kek &&
      body.device_id &&
      body.device_meta_enc &&
      body.platform
    ) {
      const newAuth = await hashAuthSecret(body.new_auth_key_b64);
      const accessToken = generateAccessToken();
      const tokenHash = await sha256Hex(accessToken);
      const now = nowUnixMs();

      await c.env.DB.batch([
        c.env.DB.prepare(
          `UPDATE vault SET
            kdf_params = ?,
            kdf_salt = ?,
            wrapped_vault_key_kek = ?,
            auth_salt = ?,
            auth_verifier = ?,
            updated_at = ?
          WHERE id = 1`,
        ).bind(
          JSON.stringify(body.new_kdf_params),
          body.new_kdf_salt,
          body.new_wrapped_vault_key_kek,
          newAuth.saltB64,
          newAuth.verifierB64,
          now,
        ),
        c.env.DB.prepare(
          `INSERT INTO devices (
            device_id, device_meta_enc, platform, token_hash, created_at, last_seen_at, revoked_at
          ) VALUES (?, ?, ?, ?, ?, ?, NULL)
          ON CONFLICT(device_id) DO UPDATE SET
            device_meta_enc = excluded.device_meta_enc,
            platform = excluded.platform,
            token_hash = excluded.token_hash,
            last_seen_at = excluded.last_seen_at,
            revoked_at = NULL`,
        ).bind(body.device_id, body.device_meta_enc, body.platform, tokenHash, now, now),
        c.env.DB.prepare(
          `INSERT INTO sync_events (entity_type, entity_id, action, rev, device_id, created_at)
           VALUES ('vault', '1', 'password_update', ?, ?, ?)`,
        ).bind(vault.key_epoch, body.device_id, now),
      ]);

      resp.device_id = body.device_id;
      resp.access_token = accessToken;
    }

    return c.json(resp);
  });

  return app;
}
