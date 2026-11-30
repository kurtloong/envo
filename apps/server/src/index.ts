import { Hono } from "hono";
import { cors } from "hono/cors";
import { ERROR_CODES } from "@envo/protocol";
import { apiError, type AppContext } from "./types";
import { vaultRoutes } from "./routes/vault";
import { authRoutes } from "./routes/auth";
import { deviceRoutes } from "./routes/devices";
import { projectRoutes } from "./routes/projects";
import { itemRoutes } from "./routes/items";
import { syncRoutes } from "./routes/sync";

export function createApp() {
  const app = new Hono<AppContext>();

  app.use("*", cors());

  app.onError((err, c) => {
    console.error("Unhandled server error:", err);
    return apiError(c, 500, ERROR_CODES.BAD_REQUEST, err.message || "Internal server error");
  });

  app.get("/api/v1/health", (c) => {
    return c.json({ ok: true, service: "envo-server", version: "0.1.0" });
  });

  app.route("/api/v1/vault", vaultRoutes());
  app.route("/api/v1/auth", authRoutes());
  app.route("/api/v1/devices", deviceRoutes());
  app.route("/api/v1/projects", projectRoutes());
  app.route("/api/v1/items", itemRoutes());
  app.route("/api/v1/sync", syncRoutes());

  return app;
}

const app = createApp();
export default app;
