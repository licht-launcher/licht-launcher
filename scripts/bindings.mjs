// Regenerates the ts-rs bindings in src/lib/generated from the Rust types.
// The export lives in crates/licht-core/tests/bindings.rs; with
// LICHT_UPDATE_BINDINGS set it writes the files instead of comparing them.
import { spawnSync } from "node:child_process";

const result = spawnSync(
  "cargo",
  ["test", "--locked", "-p", "licht-core", "--test", "bindings"],
  {
    stdio: "inherit",
    env: { ...process.env, LICHT_UPDATE_BINDINGS: "1" },
  },
);

if (result.error) {
  console.error(`Could not run cargo: ${result.error.message}`);
  process.exit(1);
}
process.exit(result.status ?? 1);
