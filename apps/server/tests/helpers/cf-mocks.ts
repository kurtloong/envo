import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import type { Env } from "../../src/types";

class MockD1PreparedStatement {
  private params: unknown[] = [];

  constructor(
    private readonly db: DatabaseSync,
    private readonly query: string,
  ) {}

  bind(...values: unknown[]) {
    if (values.length > 100) throw new Error("D1 query exceeds 100 bound parameters");
    this.params = values.map((v) => (v === undefined ? null : v));
    return this;
  }

  async first<T = Record<string, unknown>>(colName?: string): Promise<T | null> {
    const stmt = this.db.prepare(this.query);
    const row = stmt.get(...(this.params as any[])) as Record<string, unknown> | undefined;
    if (!row) return null;
    if (colName) return (row[colName] as T) ?? null;
    return row as T;
  }

  async all<T = Record<string, unknown>>() {
    const stmt = this.db.prepare(this.query);
    const results = stmt.all(...(this.params as any[])) as T[];
    return {
      results,
      success: true,
      meta: { changes: 0, last_row_id: 0, duration: 0 },
    };
  }

  async run() {
    const stmt = this.db.prepare(this.query);
    const info = stmt.run(...(this.params as any[]));
    return {
      results: [],
      success: true,
      meta: {
        changes: Number(info.changes),
        last_row_id: Number(info.lastInsertRowid),
        duration: 0,
      },
    };
  }

  // Internal synchronous executor for batch
  _execSync() {
    const stmt = this.db.prepare(this.query);
    const trimmed = this.query.trim().toUpperCase();
    if (trimmed.startsWith("SELECT")) {
      const results = stmt.all(...(this.params as any[]));
      return { results, success: true, meta: { changes: 0, last_row_id: 0, duration: 0 } };
    }
    const info = stmt.run(...(this.params as any[]));
    return {
      results: [],
      success: true,
      meta: {
        changes: Number(info.changes),
        last_row_id: Number(info.lastInsertRowid),
        duration: 0,
      },
    };
  }
}

export class MockD1Database {
  public readonly sqlite: DatabaseSync;

  constructor(migrationSql: string) {
    this.sqlite = new DatabaseSync(":memory:");
    this.sqlite.exec("PRAGMA foreign_keys = ON;");
    this.sqlite.exec(migrationSql);
  }

  prepare(query: string) {
    return new MockD1PreparedStatement(this.sqlite, query);
  }

  async batch(statements: MockD1PreparedStatement[]) {
    this.sqlite.exec("BEGIN IMMEDIATE;");
    try {
      const results = statements.map((s) => s._execSync());
      this.sqlite.exec("COMMIT;");
      return results;
    } catch (err) {
      this.sqlite.exec("ROLLBACK;");
      throw err;
    }
  }
}

export class MockR2Bucket {
  public readonly objects = new Map<string, Uint8Array>();

  async put(key: string, value: ArrayBuffer | Uint8Array | string) {
    if (typeof value === "string") {
      this.objects.set(key, new TextEncoder().encode(value));
    } else if (value instanceof ArrayBuffer) {
      this.objects.set(key, new Uint8Array(value.slice(0)));
    } else {
      this.objects.set(key, new Uint8Array(value));
    }
    return { key };
  }

  async get(key: string) {
    const bytes = this.objects.get(key);
    if (!bytes) return null;
    return {
      key,
      size: bytes.byteLength,
      async arrayBuffer() {
        return bytes.slice().buffer;
      },
    };
  }

  async delete(keys: string | string[]) {
    const list = Array.isArray(keys) ? keys : [keys];
    for (const k of list) {
      this.objects.delete(k);
    }
  }
}

export function createTestEnv(overrides?: Partial<Env>) {
  const migrationPath = resolve(__dirname, "../../migrations/0001_init.sql");
  const migrationSql = readFileSync(migrationPath, "utf8");
  const db = new MockD1Database(migrationSql);
  const blobs = new MockR2Bucket();

  const env: Env = {
    DB: db as unknown as D1Database,
    BLOBS: blobs as unknown as R2Bucket,
    SETUP_TOKEN: "test-setup-secret",
    MAX_BLOB_BYTES: "10485760",
    MAX_REVISIONS: "50",
    ...overrides,
  };

  return { env, db, blobs };
}
