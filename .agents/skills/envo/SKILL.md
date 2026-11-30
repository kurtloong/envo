---
name: envo
description: Operate Envo's desktop workspace and check the key schema of materialized dotenv files. Use for Envo sync status, project file navigation, missing variables, and value-free example templates.
---

Use the configured Envo MCP tools when the requested file pair matches the client's configuration. List names with `list_env_keys`, compare the local file against its example with `missing_env_keys`, or create a new blank example with `create_env_example`. An empty assignment is present. The comparison reports missing names only.

For a different local file pair, pass the user's paths to the CLI. From the Envo checkout the command prefix is `cargo run --quiet -p envo-dotenv --bin envo-env --`. With the CLI installed, use `envo-env` directly.

- `keys FILE` prints the names.
- `missing EXAMPLE FILE` prints names required by EXAMPLE and absent from FILE.
- `template FILE NEW_EXAMPLE` creates a new file of empty assignments. If it already exists, the command leaves it intact.

For live vault operations, use the desktop UI when native app control is available. Click the Envo menu bar or notification area icon for vault status, project and conflict counts, the last successful sync, sync now, and lock. Open the workspace for project selection, file tabs, device-specific overrides, and revision history. After editing, use 保存并同步 and check the result. Let the user enter unlock credentials in the app. For schema tasks, keep variable values, comments, and recovery material out of tool output.
