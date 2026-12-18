import type { ProjectDto } from '@/types/dto'

/** The path inside the environment: the `\\wsl.localhost\<distro>` prefix is already in the badge. */
export function displayPath(p: ProjectDto): string {
  if (p.remote) return p.remote.path
  if (!p.wslDistro) return p.path
  const m = /^\\\\wsl(?:\.localhost|\$)\\[^\\]+(\\.*)?$/i.exec(p.path)
  if (!m) return p.path
  const inner = (m[1] ?? '\\').replace(/\\/g, '/')
  return inner.replace(/^\/home\/[^/]+(?=\/|$)/, '~')
}

/**
 * Splits a branch so CSS can shorten it in the middle: the head truncates, the tail stays.
 * The end of a branch name is usually what tells two branches apart.
 */
export function splitBranch(branch: string, tail = 8): [string, string] {
  if (branch.length <= tail * 2) return [branch, '']
  return [branch.slice(0, -tail), branch.slice(-tail)]
}
