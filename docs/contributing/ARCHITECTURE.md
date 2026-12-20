# Architecture

Licht Launcher is an unofficial Minecraft: Java Edition launcher for Windows and
Linux, built with Tauri v2, React, TypeScript, Vite, and a Rust Cargo workspace.
[AGENTS.md](../../AGENTS.md) defines project rules;
[ROADMAP.md](../ROADMAP.md) tracks pending work.

## Layers

| Location | Responsibility | Boundary |
| --- | --- | --- |
| `crates/licht-core` | Manifests, downloads, Java, game execution, instances, authentication, loaders, and modpacks | Standalone Rust library without Tauri dependencies |
| `crates/licht-cli` | Command-line parsing, terminal output, and orchestration (`commands/`, shared helpers) | Delegates domain behavior to `licht-core` |
| `crates/licht-testkit` | Helpers shared by the workspace's tests, such as `LogCapture` for asserting on logs | Dev-dependency only; never shipped |
| `src-tauri` | Startup, logging configuration, typed commands, and events | Delegates domain behavior to the core |
| `src` | Screens, UI state, and calls to the Tauri adapter | No Minecraft domain logic |
| `installer` | The Windows installer app: `src-tauri` runs the launcher's embedded NSIS setup silently, `src` is its window | Self-contained; reads only the launcher's design system (`src/components/ui`, theme tokens and generic `src/lib` helpers), and nothing in the launcher imports it |

The workspace contains the `licht-core` library, the `licht-cli` command-line
application, the `licht-launcher` desktop application, and the `licht-installer`
Windows installer. Both applications call
the same core services. Core modules include `meta`, `transfer`, `game`, `instance`,
`runtime`, `store`, `auth`, `loaders`, and `modpacks`.

## Communication

```text
Frontend -> typed Tauri commands -> licht-core
Frontend <- Tauri events <- adapter handling core progress and status
```

TanStack Query handles command loading, caching, mutations, and errors. Progress
events are throttled to approximately 100 ms. Shared types are generated with
`ts-rs` into `src/lib/generated`; they are not maintained separately in TypeScript.

## Frontend layout

- `src/routes`: TanStack Router file-based routes that mount feature screens.
- `src/features`: screens and feature-specific UI behavior.
- `src/components/ui`: shared design-system components using theme tokens.
- `src/api`: bridge to the Rust backend and Tauri: typed invocation wrappers,
  Rust payload parsing, app events, and window/platform helpers.
- `src/lib`: generic helpers (`cn`, error messages, formatting) and the
  `ts-rs` types in `src/lib/generated`.

Each component lives in its own folder named after it, for example
`src/components/ui/button/`:

- `button.tsx`: markup and behavior;
- `button.styles.ts`: its Tailwind classes as an `as const` object (and `cva`
  variants), omitted when the component has no classes;
- `button.test.tsx`: its tests;
- `index.ts`: `export * from "./button";`, so imports stay
  `@/components/ui/button`.

The shadcn CLI writes flat files (`src/components/ui/<name>.tsx`). After
`pnpm dlx shadcn add <name>`, move the file into `src/components/ui/<name>/`,
move its classes into `<name>.styles.ts`, and add `index.ts` and a test.

`.vscode/settings.json` configures Tailwind CSS IntelliSense to recognize
classes inside `cn`/`cva` calls and `*Styles = { ... } as const` objects.

The generated `src/routeTree.gen.ts` is committed so typechecking does not depend
on a Vite build. Hash history (`/#/`) avoids requiring the Tauri window to rewrite
paths to `index.html`. Interface copy is English. Feature state uses React hooks
and the query/cache layer. The UI runs in WebView2 on Windows and WebKitGTK on Linux.

## Errors and logging

The core exports `CoreError`, derived with `thiserror`, and a `Result<T>` alias.
I/O errors preserve their source. Application startup uses `anyhow` to add context
at the boundary; errors propagate with `?`.
Tauri commands return `CoreError` through `commands::failure`, which logs a
warning with the full cause chain and sends only the top-level message to the
interface. Errors from outside the core use `commands::command_error` (same
behavior) or `commands::command_failure`, which shows a fixed summary and logs
the cause behind it.
Application update steps that fail log `Application update failed` with the
summary the interface shows and the full cause chain.

Logging uses `tracing` and `tracing-subscriber`, with structured text on stderr
and in `<profile>/logs/licht.<launch time>.log`. Each launch writes its own file,
named after its UTC start time, and startup keeps the 30 most recent; **Settings →
Troubleshooting** shows the folder and opens it. If the log directory cannot be
opened, the app keeps logging to stderr and records a warning instead of failing
to start. Panics are logged as errors before the default panic output.
In development builds, stderr shows one line per event in standard ANSI colors, tagged
with the launcher area that logged it (`[startup]`, `[launch]`, `[download]`,
`[update]`, and so on; see `logging/console.rs`). Events with more than four
fields of their own, such as `System information`, list them with their span fields
on aligned lines below, as do download job lifecycle events; otherwise span fields
alone keep an event on one line. Colors stay on even though `tauri dev` pipes stderr. Other
builds color stderr only when it is a terminal, and `NO_COLOR` turns colors off.
The development console shows local time; the log file always keeps the standard
format, in UTC and without colors.
Each launch logs `System information` (the build diagnostics shown in
Troubleshooting), and application update checks and downloads log their result.
Download jobs run inside a `download_job` span (job id, operation, instance,
version, Java major) and game launches inside a `launch` span (instance folder),
so their events can be told apart in the log. Player names are never span fields.
A launch logs `Launching game` (version, Java path, major and source, maximum
memory, and account kind), `Game started` with the process id, and how the game
ended with the time played; a non-zero exit code is a warning.
A failed job is logged as `Download job failed` with its full cause chain
(`licht_core::error_chain`), which `commands::failure` also uses. Jobs also log
when they start, complete (with the elapsed time), are cancelled, restart as a
repair, pause and resume, as do Pause all and Resume all. Each stage of a job also
logs `Download progress` once per tenth, under `licht_core::DOWNLOAD_PROGRESS_TARGET`;
the development console draws it as a single bar line of at most 100 columns, so it
never wraps, that redraws in place below other events; the log file leaves it out.
In the native app, the interface sends React render errors, uncaught errors and
unhandled rejections to `log_frontend_error`, which logs them as `Interface error`
(at most 20 per minute, messages truncated to 8,000 characters). Query and
mutation failures are not sent again, since their commands already log them.
`RUST_LOG` selects filtering; absent or empty values default to INFO, and invalid
filters return an error. Logs must not contain tokens, secrets, or personal data.

## Related internals

- [Storage](../internals/STORAGE.md): profile/content directories, relocation, SQLite service,
  and instance persistence.
- [Runtime](../internals/RUNTIME.md): Java selection, installation, and discovery.
- [Loaders](../internals/LOADERS.md): loader profiles and Forge/NeoForge processors.
- [Compatibility](../internals/COMPATIBILITY.md): manifest formats, legacy execution, native
  libraries, assets, logs, and known gaps.
- [Integrations](../integrations/MODRINTH.md): Modrinth, alongside
  [CurseForge](../integrations/CURSEFORGE.md) and
  [Microsoft authentication](../integrations/MICROSOFT.md).

## Testing

The core is independently testable with `cargo test -p licht-core`. Integration
tests under `crates/licht-core/tests/` mirror source domains; fixtures live under
`tests/fixtures/`. Tests use saved JSON and temporary databases without network
access. Frontend tests use Vitest, Testing Library, and jsdom.

CI checks frontend lint, types, and tests, Rust formatting, Clippy, and tests, and
builds Tauri on Windows and Ubuntu. Build/test coverage is distinct from manual
graphical validation. See [Development](DEVELOPMENT.md#implementation-and-testing)
for commands.

## References

- [Mojang version manifest](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json).
- [minecraft.wiki](https://minecraft.wiki/): JSON formats and authentication.
- Reference implementations: Prism Launcher, HMCL, portablemc, minecraft-launcher-lib.
- [Tauri v2 documentation](https://v2.tauri.app).
