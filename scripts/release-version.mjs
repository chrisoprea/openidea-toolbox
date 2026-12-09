// Release versions live in tags, not in commits on main (main is protected; nothing pushes to it).
// As a semantic-release plugin it hands the new tag and notes to the build jobs; as a script,
// `node scripts/release-version.mjs <version>` writes the version into every manifest before a build.
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs'

function replace(file, pattern, version) {
  const text = readFileSync(file, 'utf8')
  if (!pattern.test(text)) throw new Error(`no version found in ${file}`)
  writeFileSync(file, text.replace(pattern, (_, head) => `${head}${version}"`))
}

export function setVersion(version) {
  replace('package.json', /^(\s*"version": ")[^"]+"/m, version)
  replace('src-tauri/tauri.conf.json', /^(\s*"version": ")[^"]+"/m, version)
  replace('src-tauri/Cargo.toml', /^(version = ")[^"]+"/m, version)
  replace('src-tauri/Cargo.lock', /(name = "openidea-toolbox"\r?\nversion = ")[^"]+"/, version)
}

export function success(_config, { nextRelease }) {
  writeFileSync('release-notes.md', nextRelease.notes ?? '')
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `version=${nextRelease.version}\ntag=${nextRelease.gitTag}\n`)
  }
}

if (process.argv[1]?.endsWith('release-version.mjs') && process.argv[2]) {
  setVersion(process.argv[2].replace(/^v/, ''))
}
