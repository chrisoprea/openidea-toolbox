# Contributing

These rules apply to everyone, and to any coding agent working on their behalf. The project
layout, conventions and the checks to run are in [AGENTS.md](AGENTS.md).

## Issues

- One problem or request per issue.
- Bugs: your system (Windows, macOS or Linux, and the desktop on Linux), the Toolbox version,
  and steps that reproduce the problem. Logs are in the `logs` folder shown in Settings › Storage.
- Features: the problem you want solved, before the solution.

## Pull requests

- One change per pull request; link the issue it resolves (`Closes #12`).
- Reproduce a bug first, ideally with a test that fails before the fix.
- Keep the diff focused: unrelated refactors go in their own pull request.
- Title in [Conventional Commits](https://www.conventionalcommits.org/) form, e.g.
  `fix(tray): keep the popup on screen on a vertical taskbar`. Pull requests are squash-merged,
  and the title decides the release: `fix` ships a patch, `feat` a minor, `feat!` a major.
- Describe how you verified the change: the commands you ran and their results, and the
  platforms you tried. Changes to what users see need a before/after screenshot.

## Adding a product

A new IDE or tool is a JSON manifest in `src-tauri/integrations/` plus an icon in
`src/assets/products/`. The format is described in [docs/integrations.md](docs/integrations.md);
`cargo test` checks it. Describe in the pull request where the product publishes its releases
and how you checked discovery and launch on each platform it supports.
