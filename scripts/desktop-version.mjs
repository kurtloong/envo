// Keep the installer version, frontend package and native package on the same tag.
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";

const readJson = (path) => JSON.parse(readFileSync(path, "utf8"));
const version = readJson("apps/desktop/src-tauri/tauri.conf.json").version;
const frontend = readJson("apps/desktop/package.json").version;
const metadata = JSON.parse(execFileSync("cargo", [
  "metadata", "--locked", "--no-deps", "--format-version", "1",
], { encoding: "utf8" }));
const native = metadata.packages.find((pkg) => pkg.name === "envo-desktop").version;
const tag = process.argv[2];

if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version) ||
    version !== frontend || version !== native || (tag && tag !== "v" + version)) {
  throw new Error(`Desktop version mismatch: Tauri=${version}, frontend=${frontend}, Rust=${native}, tag=${tag ?? "(none)"}`);
}
const [major, minor, patch] = version.split(".").map(Number);
if (major > 255 || minor > 255 || patch > 65535) {
  throw new Error("Version exceeds Windows MSI limits (255.255.65535)");
}
console.log(version);
