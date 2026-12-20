// Regenerates the ts-rs bindings from the Rust types: the launcher's in
// src/lib/generated and the installer's in installer/src/lib/generated.
// The exports live in each crate's tests/bindings.rs; with
// LICHT_UPDATE_BINDINGS set they write the files instead of comparing them.
import { spawnSync } from "node:child_process";

for (const crate of ["licht-core", "licht-installer"]) {
  const result = spawnSync(
    "cargo",
    ["test", "--locked", "-p", crate, "--test", "bindings"],
    {
      stdio: "inherit",
      env: { ...process.env, LICHT_UPDATE_BINDINGS: "1" },
    },
  );
  if (result.error) {
    console.error(`Could not run cargo: ${result.error.message}`);
    process.exit(1);
  }
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
}
