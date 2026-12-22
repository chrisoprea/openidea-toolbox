# IPC contract

The UI talks to the Rust backend through Tauri commands named `<module>_<action>`. Arguments and
results are camelCase JSON. The frontend calls them through `call<T>()` in `src/lib/ipc.ts`, which
never throws and returns:

```ts
{ success: true, data: T, error: null } | { success: false, data: null, error: AppError }
```

Types live in `src/types/dto.ts` (Rust: `src-tauri/src/application/dto`). `src/lib/mock/backend.ts`
is an executable reference implementation used by the browser preview, Vitest and Playwright; the
Rust commands and the mock must agree.

## Errors

`AppError = { code, message, details? }`. `code` is one of `VALIDATION_ERROR`, `NOT_FOUND`,
`PERMISSION_DENIED`, `IO_ERROR`, `PROCESS_ERROR`, `NETWORK_ERROR`, `DATABASE_ERROR`,
`INTEGRATION_ERROR`, `UNSUPPORTED_CAPABILITY`, `UPDATE_ERROR`. `message` is shown to the user;
`details` is diagnostic and only present in debug builds.

## Commands

| Command | Args | Returns |
|---|---|---|
| `projects_list` | `query: ProjectQuery` | `Page<ProjectDto>` |
| `projects_get` / `projects_remove` | `id` | `ProjectDto` / `null` |
| `projects_technologies` | — | `string[]` |
| `projects_register` | `path` | `ProjectDto` |
| `projects_update` | `request: ProjectUpdate` | `ProjectDto` |
| `projects_set_favorite` / `projects_set_pinned` | `id, value` | `ProjectDto` |
| `projects_open` | `id, installationId \| null` | `LaunchAccepted` (outcome via `process-started`) |
| `projects_open_explorer` / `_terminal` / `_git_remote` | `id` | `null` |
| `projects_import_recent` | — | number of projects changed |
| `projects_scan` / `projects_scan_cancel` | — / `scanId` | `{ scanId }` / `null` |
| `groups_list` / `_create` / `_rename` / `_delete` | — / `name` / `id, name` / `id` | `GroupDto[]` / `GroupDto` / `GroupDto` / `null` |
| `tags_list` | — | `string[]` |
| `scan_roots_list` / `_add` / `_remove` / `_set_enabled` | — / `path` / `id` / `id, enabled` | `ScanRootDto[]` / `ScanRootDto` / `null` / `ScanRootDto` |
| `products_list` / `products_detect` | — | `ProductDto[]` / `DetectionReport[]` |
| `products_open_download` | `productKey` | `null` |
| `products_install` | `productKey` | `InstallationDto[]` (download, verify, install, detect) |
| `installations_list` | `productKey \| null` | `InstallationDto[]` |
| `installations_register` | `productKey, executablePath` | `InstallationDto` |
| `installations_rename` / `_set_default` / `_set_launch_args` / `_remove` | `id, name` / `id` / `id, args` / `id` | `InstallationDto` / `InstallationDto` / `InstallationDto` / `null` |
| `installations_launch` | `installationId, projectId \| null` | `LaunchAccepted` |
| `installations_run_as_admin` / `_reveal` | `id` | `null` (run as admin: Windows only) |
| `installations_uninstall` | `id` | `'removed'` (Toolbox-managed copy) or `'started'` (product uninstaller) |
| `installations_reorder` | `ids: string[]` | `null` |
| `updates_get_status` / `updates_check` | — | `UpdateStatusDto[]` |
| `updates_install` | `installationId` | `UpdateStatusDto` (only after the user confirmed) |
| `popup_dialog_open` | `open` | `null`; while true, losing focus does not hide the popup (a native dialog is up) |
| `toolbox_update_check` | — | `ToolboxUpdateDto`: the Toolbox's own update from `latest.json`; `canInstall` is false for Linux deb/rpm installs |
| `toolbox_update_install` | — | downloads, verifies the signature, installs and restarts the Toolbox (does not return on success) |
| `settings_get` / `settings_update` | — / `settings: SettingsDto` | `SettingsDto` (an update applies `general.icon` to the tray at once) |
| `storage_info` / `storage_backup` | — / `path` | `StorageInfo` / path of the backup file |
| `wsl_distros` | — | `string[]` (empty outside Windows) |

## Events

| Event | Payload |
|---|---|
| `project-scan-progress` / `-completed` / `-failed` | `ScanProgress` / `ScanResult` / `{ scanId, message }` |
| `product-detection-completed` | `DetectionReport[]` |
| `update-check-completed` | `UpdateStatusDto[]` |
| `update-download-progress` | `DownloadProgress` |
| `process-started` | `ProcessEvent` |
| `projects-changed` / `installations-changed` | — (reload the list) |
| `popup-hidden` | — (close open menus and dialogs) |
