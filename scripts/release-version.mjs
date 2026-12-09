// Local semantic-release plugin: writes the next version into every manifest that carries it,
// and hands the version and notes to the build jobs of the release workflow.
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

export function prepare(_config, { nextRelease, logger }) {
  setVersion(nextRelease.version)
  logger.log('Set version %s', nextRelease.version)
}

export function success(_config, { nextRelease }) {
  writeFileSync('release-notes.md', nextRelease.notes ?? '')
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `version=${nextRelease.version}\ntag=${nextRelease.gitTag}\n`)
  }
}
