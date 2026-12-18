import { describe, expect, it } from 'vitest'
import type { ProjectDto } from '@/types/dto'
import { displayPath, splitBranch } from './display'

const project = (path: string, wslDistro: string | null = null): ProjectDto =>
  ({ path, wslDistro, remote: null }) as ProjectDto

describe('displayPath', () => {
  it('drops the WSL prefix and shortens the home folder', () => {
    expect(displayPath(project('\\\\wsl.localhost\\Ubuntu\\home\\dev\\projects\\x', 'Ubuntu'))).toBe('~/projects/x')
    expect(displayPath(project('\\\\wsl$\\Debian\\srv\\app', 'Debian'))).toBe('/srv/app')
  })
  it('keeps local paths', () => {
    expect(displayPath(project('D:\\Projects\\eccd'))).toBe('D:\\Projects\\eccd')
  })
})

describe('splitBranch', () => {
  it('keeps short branches whole', () => {
    expect(splitBranch('main')).toEqual(['main', ''])
  })
  it('keeps the end of long branches', () => {
    expect(splitBranch('feature/settings-page')).toEqual(['feature/setti', 'ngs-page'])
  })
})
