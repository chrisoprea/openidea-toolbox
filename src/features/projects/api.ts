import { call } from '@/lib/ipc'
import type { GroupDto, LaunchAccepted, Page, ProjectDto, ProjectQuery, ProjectUpdate, ScanRootDto } from '@/types/dto'

export const projectsApi = {
  list: (query: ProjectQuery) => call<Page<ProjectDto>>('projects_list', { query }),
  get: (id: string) => call<ProjectDto>('projects_get', { id }),
  technologies: () => call<string[]>('projects_technologies'),
  register: (path: string) => call<ProjectDto>('projects_register', { path }),
  update: (request: ProjectUpdate) => call<ProjectDto>('projects_update', { request }),
  remove: (id: string) => call<null>('projects_remove', { id }),
  setFavorite: (id: string, value: boolean) => call<ProjectDto>('projects_set_favorite', { id, value }),
  setPinned: (id: string, value: boolean) => call<ProjectDto>('projects_set_pinned', { id, value }),
  open: (id: string, installationId?: string) => call<LaunchAccepted>('projects_open', { id, installationId: installationId ?? null }),
  openExplorer: (id: string) => call<null>('projects_open_explorer', { id }),
  openTerminal: (id: string) => call<null>('projects_open_terminal', { id }),
  openGitRemote: (id: string) => call<null>('projects_open_git_remote', { id }),
  importRecent: () => call<number>('projects_import_recent'),
  scan: () => call<{ scanId: string }>('projects_scan'),
  cancelScan: (scanId: string) => call<null>('projects_scan_cancel', { scanId }),
}

export const groupsApi = {
  list: () => call<GroupDto[]>('groups_list'),
  create: (name: string) => call<GroupDto>('groups_create', { name }),
  rename: (id: string, name: string) => call<GroupDto>('groups_rename', { id, name }),
  remove: (id: string) => call<null>('groups_delete', { id }),
}

export const tagsApi = { list: () => call<string[]>('tags_list') }

export const scanRootsApi = {
  list: () => call<ScanRootDto[]>('scan_roots_list'),
  add: (path: string) => call<ScanRootDto>('scan_roots_add', { path }),
  remove: (id: string) => call<null>('scan_roots_remove', { id }),
  setEnabled: (id: string, enabled: boolean) => call<ScanRootDto>('scan_roots_set_enabled', { id, enabled }),
}
