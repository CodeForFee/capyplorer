// Tauri bundles external binaries named <name>-<target-triple>.exe.
// Copy the freshly built indexer service there before bundling (or dev: `node copy-sidecar.mjs debug`).
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const profile = process.argv[2] ?? "release";
const dest = join(root, "app", "binaries");
mkdirSync(dest, { recursive: true });
copyFileSync(
  join(root, "target", profile, "capyplorer-indexer.exe"),
  join(dest, "capyplorer-indexer-x86_64-pc-windows-msvc.exe"),
);
console.log("sidecar copied");
