// Runs the Tauri CLI on the installer app in installer/ instead of the launcher
// in src-tauri/. Arguments after the script name go to `tauri`, such as `dev`
// or `build --no-bundle`.
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const rootDir = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
);

const tauri = path.join(
  rootDir,
  "node_modules",
  "@tauri-apps",
  "cli",
  "tauri.js",
);

const result = spawnSync(process.execPath, [tauri, ...process.argv.slice(2)], {
  stdio: "inherit",
  env: {
    ...process.env,
    TAURI_APP_PATH: path.join(rootDir, "installer", "src-tauri"),
    TAURI_FRONTEND_PATH: path.join(rootDir, "installer"),
  },
});

if (result.error) {
  console.error(`Could not run the Tauri CLI: ${result.error.message}`);
  process.exit(1);
}
process.exit(result.status ?? 1);
