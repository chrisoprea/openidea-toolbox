# OpenIDEA Toolbox — contributor guide

Tauri 2 tray app (Rust backend, Vue 3 + TypeScript UI) that discovers, launches and updates the
OpenIDEA family of IDEs and keeps a catalog of the user's projects. Windows, macOS and Linux.
The UI is a compact popup anchored to the tray icon, not a full window: keep it that way.

## Layout

- `src-tauri/src/` — the backend, layered:
  - `application/commands/` — Tauri commands, one file per area. Thin: parse arguments, call a
    service or repository, return a DTO. Every command returns `AppResult<T>`.
  - `application/services/` — use cases (scan, detection and launch, recent-project import,
    updates, uninstall). Report progress through `EventSink` (`application/events.rs`), never
    through `AppHandle` directly, so they run in tests.
  - `application/dto/` — IPC types, camelCase JSON. Mirrored by hand in `src/types/dto.ts`.
  - `persistence/` — SQLite repositories: plain async functions over `SqlitePool`.
  - `integrations/` — product manifests: `manifest.rs` (format and validation) and `mod.rs`
    (discovery, version detection, launch arguments). Products live in `src-tauri/integrations/*.json`.
  - `infrastructure/` — I/O: database, filesystem (scanner, technology detector, Git, archives),
    HTTP (releases, verified downloads), processes, `platform/` (everything that differs per OS),
    `windows/` (registry, PE versions).
  - `domain/` — pure types (`ProductVersion`). `shared/` — paths, WSL and remote project paths.
  - `tray.rs` — tray icon, popup placement and show/hide. `lib.rs` — startup and background jobs.
- `src-tauri/migrations/` — SQLite schema, applied in order on startup.
- `src/` — the UI:
  - `app/layouts/AppShell.vue` — the popup: header, Tools/Projects tabs, settings sub-page.
  - `features/<area>/` — `api.ts` (typed `call()` wrappers), a Pinia store, its views.
  - `components/ui/` — primitives (Button, Dialog, Menu…); `components/popup/` — popup chrome.
  - `lib/` — `ipc.ts` (`call<T>()`), `events.ts`, `platform.ts` (OS and shortcut notation),
    `mock/` (in-memory backend for `pnpm dev`, Vitest and Playwright).
  - `locales/en.json` — every user-visible string.
- `e2e/` — Playwright tests against the mock backend. `design/` — icon sources: `icons.mjs` draws
  the box icons, `icons/` holds the others. A new icon also goes in `tray.rs`, `src/lib/icons.ts` and `en.json`.
- `docs/` — [integrations](docs/integrations.md) (manifest format, with
  `integration.schema.json`) and the [IPC contract](docs/ipc.md).

## Commands

| | |
|---|---|
| `pnpm install` | dependencies |
| `pnpm tauri dev` | run the app |
| `pnpm dev` | UI only, in a browser, on the mock backend (`?platform=macos` or `linux` to preview another OS) |
| `pnpm typecheck` · `pnpm test` · `pnpm e2e` | frontend checks |
| `cargo fmt --check` · `cargo clippy --all-targets -- -D warnings` · `cargo test` | backend checks, in `src-tauri/` |
| `pnpm icons` | re-render the selectable icons (popup, tray) and the app icon |

On Windows run cargo from PowerShell or cmd: Git Bash's `link` shadows the MSVC linker.
Linux checks from any OS, with Docker:

```bash
docker build -t toolbox-linux -f docker/linux-check.Dockerfile docker
docker run --rm -v "$PWD:/src" -v toolbox-target:/target toolbox-linux
```

macOS is checked in CI only (`.github/workflows/ci.yml`).

## Rules

- **A change to the IPC contract touches four places:** the Rust command (and its
  registration in `lib.rs`), `src/types/dto.ts`, the feature's `api.ts`, and the mock in
  `src/lib/mock/backend.ts`. Update `docs/ipc.md` too.
- **Platform differences** live in `infrastructure/platform` (or `windows/`) behind `cfg`, with
  one function per behaviour; services and commands stay platform-neutral. Show
  platform-only UI with `platform` / `isWindows` from `src/lib/platform.ts`, and write shortcuts
  with `shortcut()`.
- **Processes** get their arguments as an array, never through a shell. Nothing runs elevated
  unless the user picked "Run as administrator".
- **Toolbox self-update** goes through `tauri-plugin-updater`: `plugins.updater` in
  `tauri.conf.json` holds the feed URL and the public key; releases are signed with the
  `TAURI_SIGNING_PRIVATE_KEY` secret. Never change the public key: installed copies could no
  longer update.
- **Downloads** are installed only after their minisign signature or SHA-256 checksum checks out
  (`infrastructure/http/download.rs`), and only after the user confirmed. Archives never write
  outside their target (`infrastructure/filesystem/archive.rs`).
- **Products are data.** Behaviour shared by all products belongs in `integrations/` or a service,
  never a `match` on a product key. `cargo test` validates every manifest.
- **Schema changes** go in a new numbered file in `migrations/`; never edit an applied one.
- **Strings** go in `src/locales/en.json`; remove a key when nothing uses it.
- **Comments** say why, not what, and stay sparse. Don't reference tickets, plans or past
  versions of the code.
- **Tests:** a backend change comes with a unit test next to the code (`#[cfg(test)]`, in-memory
  SQLite via `connect_memory()`, events via `Recorder`). UI behaviour gets a Vitest or Playwright test.

## Commits and releases

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/):
`type(scope): summary`. They decide the version: every push to `main` runs semantic-release
(`.releaserc.json`, `.github/workflows/release.yml`), which turns `fix` into a patch, `feat` into
a minor and `!` / `BREAKING CHANGE:` into a major release, tags the commit, builds every platform
and publishes the release. `docs`, `test`, `refactor`, `ci`, `chore` and `build` release nothing.
The release version lives in the tag: the build writes it into `package.json`, `tauri.conf.json`
and `Cargo.toml`, and the copies on `main` are not bumped. `main` is protected: changes arrive as
squash-merged pull requests with green CI.

## Verification

Before you call a change done, run the checks for what you touched and say what you ran:

- Backend: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and the
  Docker Linux run when the change touches `cfg`-gated or platform code.
- Frontend: `pnpm typecheck`, `pnpm test`, `pnpm e2e`.
- A visible change: check it in `pnpm dev` (light and dark theme), and on the real app when it
  depends on the window or tray. State which platforms you could not check.
