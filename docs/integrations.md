# Adding a product (IDE or tool)

Every product the Toolbox manages is one JSON manifest. Most products need no Rust code at all:
the manifest says where the product is installed, how to open a project with it, where its own
recent-projects list lives and where its releases come from. The Toolbox derives the product's
capabilities from what the manifest declares, so the UI only offers what actually works.

## Checklist

1. **Manifest**: `src-tauri/integrations/<key>.json` (copy the closest existing one).
2. **Register it**: add one line to `MANIFESTS` in `src-tauri/src/integrations/manifest.rs`.
3. **Icon**: `src/assets/products/<key>.png`, 128×128, cropped to the tile (no transparent
   margin), from the product's own repository. Without an icon a generated mark is shown.
4. **Check**: `cargo test` (validates every manifest and that its icon exists) and
   `pnpm typecheck`.
5. **Try it**: `pnpm tauri dev`, then Settings → Detect, launch a project, Get, Update.

Editors that understand JSON Schema autocomplete and validate the manifest through its
`"$schema": "../../docs/integration.schema.json"` line.

## Manifest reference

```jsonc
{
  "$schema": "../../docs/integration.schema.json",
  "key": "crabcraft",                       // stable id: lowercase, digits, dashes; also the icon name
  "displayName": "CrabCraft",
  "description": "Native IDE for Rust.",
  "homepage": "https://github.com/RafaelMendes1407/CrabCraft",
  "projectTechnologies": ["Rust"],         // offered for these projects; [] = any project

  // The same on every OS:
  "version": { "args": ["--version"] },     // optional; program metadata is the fallback
  "launch": {
    "project": ["{args}", "{project}"],     // omit if the product does not open projects
    "waitForExit": false                    // true for CLI launchers that exit 0 on success
  },
  "releases": { "github": "RafaelMendes1407/CrabCraft" },

  // Per OS; a product without a section for an OS is not offered there.
  "platforms": {
    "windows": {
      "discovery": {                        // all sources are combined and de-duplicated
        "executables": ["CrabCraft.exe"],
        "registryNames": ["CrabCraft"],     // Uninstall DisplayName prefixes
        "registryKeys": ["{6E1F…}_is1"],    // exact Uninstall subkeys (Inno Setup AppId)
        "knownDirs": ["%LOCALAPPDATA%/Programs/CrabCraft"],
        "cliWrappers": []                   // .cmd files whose body names the real .exe
      },
      "recentProjects": { "format": "pathList", "file": "%APPDATA%/CrabCraft/settings.json", "pointer": "/recent_workspaces" },
      "installer": {                        // optional: enables Get and Update
        "assetSuffix": "-setup.exe",
        "package": "inno",                  // Windows: nsis | inno | zip; Linux: appImage | tarGz; macOS: appTarGz | appZip
        "verify": { "sha256Sums": "SHA256SUMS.txt" }
      }
    },
    "linux": {
      "discovery": {
        "executables": ["crabcraft"],       // one * allowed, matched ignoring case: "OpenIDEA*.AppImage"
        "desktopIds": ["crabcraft"],        // crabcraft.desktop in the XDG data dirs → its Exec
        "knownDirs": ["%HOME%/.local/bin", "/opt/CrabCraft"]
      },
      "recentProjects": { "format": "pathList", "file": "%XDG_DATA_HOME%/CrabCraft/settings.json", "pointer": "/recent_workspaces" }
    },
    "macos": {
      "discovery": {
        "executables": ["CrabCraft.app"],   // looked up in /Applications and ~/Applications
        "bundleIds": ["io.github.rafaelmendes1407.crabcraft"]  // finds renamed bundles too
      },
      "recentProjects": { "format": "pathList", "file": "%APP_SUPPORT%/CrabCraft/settings.json", "pointer": "/recent_workspaces" }
    }
  }
}
```

### Where products are found

| OS | Sources |
|---|---|
| Windows | Uninstall registry (`registryNames`, `registryKeys`), `knownDirs`, `cliWrappers`, PATH |
| Linux | Desktop entries (`desktopIds`, and any entry whose program matches `executables`: user, system and Flatpak export dirs), `knownDirs`, `~/Applications` and `~/AppImages`, PATH |
| macOS | `.app` bundles in `/Applications` and `~/Applications` by name or `bundleIds`, `knownDirs`, a command on PATH linking into the bundle |

On macOS the installation's executable is the bundle's `Contents/MacOS/<CFBundleExecutable>`, so
launch arguments such as `--cli` reach the program directly; the version comes from `Info.plist`.
On Linux an AppImage's version is read from its file name when `version.args` gives none.

### Paths

Paths use `/` and never contain `..`. They start with a variable of their platform, or (Unix) a
system install prefix:

| Platform | Allowed |
|---|---|
| `windows` | `%APPDATA%`, `%LOCALAPPDATA%`, `%USERPROFILE%`, `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%ProgramData%` |
| `linux` | `%HOME%`, `%XDG_CONFIG_HOME%` (default `~/.config`), `%XDG_DATA_HOME%` (default `~/.local/share`), `/opt/…`, `/usr/…` |
| `macos` | `%HOME%`, `%APP_SUPPORT%` (`~/Library/Application Support`), `/Applications/…`, `/opt/…` |

A Rust app using `dirs::data_dir()` keeps its files in `%APPDATA%`, `%XDG_DATA_HOME%` and
`%APP_SUPPORT%`; a Tauri app's config dir is `%APPDATA%`, `%XDG_CONFIG_HOME%` and `%APP_SUPPORT%`.

### Launch

`{project}` is replaced by the project folder as **one argument** (never spliced into a string),
so paths with spaces or quotes are safe. `{args}` is where the user's custom launch arguments go;
without it they come first. Examples:

| Product | `launch.project` |
|---|---|
| OpenIDEA (`openidea.exe --cli <path>`) | `["--cli", "{args}", "{project}"]` + `waitForExit: true` |
| Typical IDE (`app.exe <path>`) | `["{args}", "{project}"]` |
| Needs a flag (`app.exe --open <path>`) | `["{args}", "--open", "{project}"]` |

### Recent projects formats

| `format` | File shape | Used by |
|---|---|---|
| `openidea` | `[{ "path": "...", "openedAtMs": 1.7e12 }]`, optional `groupsFile` `[{ "name", "paths": [] }]` | OpenIDEA |
| `pathList` | any JSON with an array of paths at `pointer`, newest first; files (e.g. `.sln`) count as their folder | DotCraft, CrabCraft |

A product with another format (e.g. JetBrains `recentProjects.xml`, VS Code `storage.json`) needs
a new `RecentSpec` variant in `manifest.rs` and its parser in
`src-tauri/src/application/services/recent.rs`, with a test using a real sample file.

### Releases and installation

| `releases` | Meaning |
|---|---|
| `{ "github": "owner/repo" }` | Stable = newest non-prerelease, nightly includes prereleases |
| `{ "tauriManifest": { stable, nightly, stablePage, nightlyPage } }` | Tauri updater `latest.json` per channel (rolling nightly tags work) |

| `package` | Behaviour |
|---|---|
| `nsis` | Tauri NSIS installer, passive (`/P`, `/UPDATE` on update) |
| `inno` | Inno Setup, silent with progress, per user |
| `zip` | Windows portable build extracted into `%LOCALAPPDATA%/Programs/<displayName>` |
| `appImage` | Linux AppImage copied (executable) into `$XDG_DATA_HOME/OpenIDEAToolbox/apps/<displayName>`; older AppImages there are removed |
| `tarGz` | Linux portable build extracted into `$XDG_DATA_HOME/OpenIDEAToolbox/apps/<displayName>` (permissions and links kept) |
| `appTarGz` | macOS `.app` in a `.app.tar.gz` (Tauri updater format), installed as `~/Applications/<displayName>.app` |
| `appZip` | macOS `.zip` holding a `.app`, installed as `~/Applications/<displayName>.app` |

Portable packages (all but `nsis`/`inno`) go to that Toolbox-managed location, which discovery also
searches; updates replace only a copy living there, atomically (the previous build is restored if
anything fails). A single top-level folder in an archive is flattened. Archive entries may not
leave the target (no `..`, absolute paths or outside links).

`assetSuffix` is a string, or one suffix per architecture:
`{ "x64": "-linux-x64.tar.gz", "arm64": "-linux-arm64.tar.gz" }`. Without a suffix for the running
architecture the product has no Get/Update there. Every suffix must end with the package's
extension (`.exe`, `.zip`, `.AppImage`, `.tar.gz`, `.app.tar.gz`). For `tauriManifest` releases the
assets are the `latest.json` entries for the running system (`linux-x86_64-*`, `darwin-aarch64-*`, …).

`verify` is mandatory, in order of preference:

1. `{ "minisign": "<base64 public key>" }`: Tauri signatures, from the manifest or `<asset>.sig`.
2. `{ "sha256Sums": "SHA256SUMS.txt" }`: checksum list published with the release.
3. `"releaseSize"`: only when the product publishes no checksums (GitHub releases only). Ask the
   product's maintainers to publish checksums if you use this.

## Rules the validation enforces

- Unique `key`; `displayName` is a plain folder-safe name.
- Each platform section is checked by its own rules, on every OS: `.exe` names on Windows, plain
  names (one `*`) on Linux, `.app` names on macOS; registry fields only on Windows, `desktopIds`
  only on Linux, `bundleIds` only on macOS; paths use that platform's variables only.
- At least one platform; an installer package must install on its platform.
- All URLs are `https://`.
- `launch.project` contains `{project}` exactly once and placeholders are whole arguments.
- Unknown fields are errors, so typos are caught in `cargo test`.

## When a manifest is not enough

Behaviour shared by all products lives in `src-tauri/src/integrations/mod.rs` (discovery,
version, launch) and `src-tauri/src/application/services/` (updates, recent projects). Extend
those generically (a new `format`, `package` or `verify` kind) rather than special-casing a
product, and add a test with a real-world sample.
