<p align="center">
  <img src="design/app-icon.svg" alt="" width="72">
</p>

<h1 align="center">OpenIDEA Toolbox</h1>

<p align="center">
  Your IDEs and projects, one click from the tray.
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a>
  &nbsp;·&nbsp;
  <a href="#products">Products</a>
  &nbsp;·&nbsp;
  <a href="#build-from-source">Build</a>
  &nbsp;·&nbsp;
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

<p align="center">
  <img src="docs/promo.avif" alt="OpenIDEA Toolbox: open a project from the tray popup, update an IDE, pick an icon" width="100%">
</p>

OpenIDEA Toolbox is a small tray app for the OpenIDEA family of native IDEs. It finds the IDEs
you have installed, keeps them up to date, and opens any of your projects in the right one,
from a popup next to the system tray.

- **Projects** — found by scanning your folders and imported from each IDE's recent list,
  with Git branch, technologies, groups, favourites and search. Local, WSL, SSH and dev
  container projects.
- **Tools** — every installed IDE and version, launched, updated, revealed or uninstalled
  from one list. Missing ones are installed with **Get**.
- **Updates** — checked in the background; downloads are verified (minisign signatures or
  published SHA-256 checksums) before anything is installed, and only after you confirm.

Native on Windows, macOS and Linux (x64 and arm64). Rust and Tauri 2, about 10 MB.

## Products

| Product | What it is | Windows | macOS | Linux |
|---|---|:---:|:---:|:---:|
| [OpenIDEA](https://github.com/l0ng-ai/openidea) | The IntelliJ-style IDE, rebuilt in Rust | ✓ | ✓ | ✓ |
| [CrabCraft](https://github.com/RafaelMendes1407/CrabCraft) | Native IDE for Rust | ✓ | ✓ | ✓ |
| [DotCraft](https://github.com/javy-fernandez/dotcraft) | Native IDE for .NET and C# | ✓ | ✓ | ✓ |
| [DataCraft](https://github.com/javy-fernandez/datacraft) | Database client for SQL and NoSQL | ✓ | | ✓ |

Each product is one JSON file in [`src-tauri/integrations/`](src-tauri/integrations). Adding
yours takes no Rust: see [Integrating a product](docs/integrations.md).

## Install

Download the package for your system from the [latest release](../../releases/latest):

| System | Package |
|---|---|
| Windows | `.msi` or `-setup.exe` |
| macOS | `.dmg` (Apple silicon: `aarch64`, Intel: `x64`) |
| Debian, Ubuntu | `.deb` |
| Fedora, openSUSE | `.rpm` |
| Other Linux | `.AppImage` |

The Toolbox updates itself: when a new version is out, the popup offers to restart into it.
Packages are signed and checked before they are installed. Debian and Fedora packages are the
exception: update those with your package manager.

On GNOME, the tray icon needs the
[AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/).
Without it, open the Toolbox from the app menu: on Linux it shows its popup whenever you start it.

## Build from source

Requirements: Rust (stable), Node 22+ and pnpm 10, plus the system libraries for Tauri:

- **Windows** — Visual Studio Build Tools with *Desktop development with C++*.
- **macOS** — Xcode Command Line Tools.
- **Linux** — `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf`.

```bash
pnpm install
pnpm tauri dev      # run with hot reload
pnpm tauri build    # installers for the current system
```

`pnpm dev` runs the UI alone in a browser, against an in-memory mock of the backend.

## Documentation

- [Integrating a product](docs/integrations.md) — the manifest format.
- [IPC contract](docs/ipc.md) — commands and events between the UI and the backend.
- [AGENTS.md](AGENTS.md) — architecture, conventions and checks, for people and coding agents.

## License

[Apache License 2.0](LICENSE). Security problems: see [SECURITY.md](SECURITY.md).
