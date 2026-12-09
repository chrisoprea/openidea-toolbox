/**
 * In-memory implementation of the IPC contract, used when the UI runs outside Tauri
 * (browser preview, Vitest, Playwright). Mirrors docs/ipc.md.
 */
import { mockIPC } from '@tauri-apps/api/mocks'
import { emit } from '@tauri-apps/api/event'
import type {
  InstallationDto, Page, ProjectDto, ProjectQuery, ProjectUpdate, SettingsDto,
} from '@/types/dto'
import { Events } from '@/lib/events'
import * as seed from './data'

type Args = Record<string, any>
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Handler = (args: any) => unknown

function fail(code: string, message: string): never {
  throw { code, message }
}

export function createMockBackend() {
  const projects = seed.seedProjects()
  const groups = seed.seedGroups()
  const roots = seed.seedRoots()
  const products = seed.seedProducts()
  let installations = seed.seedInstallations()
  let updates = seed.seedUpdates(installations)
  let settings = seed.defaultSettings()
  const scans = new Map<string, { cancelled: boolean }>()

  const project = (id: string) => projects.find((p) => p.id === id) ?? fail('NOT_FOUND', 'Project not found')
  const installation = (id: string) => installations.find((i) => i.id === id) ?? fail('NOT_FOUND', 'Installation not found')

  function listProjects(q: ProjectQuery = {}): Page<ProjectDto> {
    const search = q.search?.trim().toLowerCase()
    let rows = projects.filter((p) =>
      (!search || p.name.toLowerCase().includes(search) || p.path.toLowerCase().includes(search)) &&
      (!q.technology || p.technologies.includes(q.technology)) &&
      (!q.groupId || p.groupIds.includes(q.groupId)) &&
      (!q.tag || p.tags.includes(q.tag)) &&
      (!q.favoritesOnly || p.isFavorite))
    const sorters: Record<string, (a: ProjectDto, b: ProjectDto) => number> = {
      name: (a, b) => a.name.localeCompare(b.name),
      lastOpened: (a, b) => (b.lastOpenedAt ?? '').localeCompare(a.lastOpenedAt ?? ''),
      dateAdded: (a, b) => b.createdAt.localeCompare(a.createdAt),
    }
    rows = rows.sort((a, b) => Number(b.isPinned) - Number(a.isPinned) || sorters[q.sort ?? 'name']!(a, b))
    const start = Number(q.cursor ?? 0)
    const limit = q.limit ?? 200
    const items = rows.slice(start, start + limit)
    return { items, total: rows.length, nextCursor: start + limit < rows.length ? String(start + limit) : null }
  }

  function syncCounts() {
    for (const g of groups) g.projectCount = projects.filter((p) => p.groupIds.includes(g.id)).length
    for (const p of products) p.installationCount = installations.filter((i) => i.productKey === p.productKey).length
  }

  function launch(installationId: string, projectId: string | null) {
    installation(installationId)
    const launchId = seed.id('launch')
    if (projectId) {
      const p = project(projectId)
      p.lastOpenedAt = new Date().toISOString()
    }
    setTimeout(() => emit(Events.processStarted, { launchId, installationId, projectId, ok: true, pid: 4242, message: null }), 300)
    return { launchId }
  }

  async function runScan(scanId: string) {
    const state = scans.get(scanId)!
    const extra = ['shop-frontend', 'reporting-jobs', 'auth-gateway']
    let found = 0
    for (let step = 1; step <= 10; step++) {
      await new Promise((r) => setTimeout(r, 180))
      if (state.cancelled) break
      if (step % 3 === 0 && extra.length) {
        const name = extra.shift()!
        const path = `D:\\Work\\${name}`
        if (!projects.some((p) => p.path === path)) {
          projects.push({
            id: seed.id('prj'), name, path, projectType: 'Node.js', description: null, technologies: ['Node.js', 'Git'],
            tags: [], groupIds: [], isFavorite: false, isPinned: false, gitRemoteUrl: null, gitBranch: 'main',
            missing: false, lastOpenedAt: null, lastProductKey: null, wslDistro: null, remote: null, createdAt: new Date().toISOString(),
          })
          found++
        }
      }
      await emit(Events.scanProgress, { scanId, visitedDirs: step * 137, found, currentPath: `D:\\Work\\dir-${step}` })
    }
    await emit(Events.scanCompleted, { scanId, added: found, updated: 0, missing: 0, cancelled: state.cancelled, durationMs: 1800 })
    scans.delete(scanId)
  }

  const handlers: Record<string, Handler> = {
    projects_list: ({ query }) => listProjects(query),
    projects_get: ({ id }) => project(id),
    projects_technologies: () => [...new Set(projects.flatMap((p) => p.technologies))].sort(),
    projects_register: ({ path }: { path: string }) => {
      if (!/^[a-zA-Z]:\\/.test(path)) fail('VALIDATION_ERROR', 'Path must be absolute')
      if (projects.some((p) => p.path.toLowerCase() === path.toLowerCase())) fail('VALIDATION_ERROR', 'Project is already registered')
      const name = path.split('\\').filter(Boolean).pop() ?? path
      const p: ProjectDto = {
        id: seed.id('prj'), name, path, projectType: null, description: null, technologies: [], tags: [], groupIds: [],
        isFavorite: false, isPinned: false, gitRemoteUrl: null, gitBranch: null, missing: false, lastOpenedAt: null, lastProductKey: null, wslDistro: null, remote: null,
        createdAt: new Date().toISOString(),
      }
      projects.push(p)
      return p
    },
    projects_update: ({ request }: { request: ProjectUpdate }) => {
      const p = project(request.id)
      if (request.name !== undefined) {
        if (!request.name.trim()) fail('VALIDATION_ERROR', 'Name is required')
        p.name = request.name.trim()
      }
      if (request.description !== undefined) p.description = request.description
      if (request.tags) p.tags = [...new Set(request.tags.map((t) => t.trim()).filter(Boolean))]
      if (request.groupIds) p.groupIds = request.groupIds
      syncCounts()
      return p
    },
    projects_remove: ({ id }) => {
      const i = projects.findIndex((p) => p.id === id)
      if (i < 0) fail('NOT_FOUND', 'Project not found')
      projects.splice(i, 1)
      return null
    },
    projects_set_favorite: ({ id, value }) => ((project(id).isFavorite = value), project(id)),
    projects_set_pinned: ({ id, value }) => ((project(id).isPinned = value), project(id)),
    projects_open: ({ id, installationId }) => {
      const p = project(id)
      const settingsKey = settings.ide.defaultProductKey
      const inst = installationId
        ? installation(installationId)
        : installations.find((i) => i.productKey === settingsKey && i.isDefault) ?? fail('NOT_FOUND', 'No default installation configured')
      return launch(inst.id, p.id)
    },
    projects_open_explorer: ({ id }) => (project(id), null),
    projects_open_terminal: ({ id }) => (project(id), null),
    projects_open_git_remote: ({ id }) => (project(id).gitRemoteUrl ? null : fail('NOT_FOUND', 'Project has no Git remote')),
    projects_import_recent: () => 0,
    projects_scan: () => {
      const scanId = seed.id('scan')
      scans.set(scanId, { cancelled: false })
      void runScan(scanId)
      return { scanId }
    },
    projects_scan_cancel: ({ scanId }) => {
      const s = scans.get(scanId)
      if (s) s.cancelled = true
      return null
    },

    groups_list: () => (syncCounts(), [...groups].sort((a, b) => a.sortOrder - b.sortOrder)),
    groups_create: ({ name }) => {
      if (!name?.trim()) fail('VALIDATION_ERROR', 'Name is required')
      if (groups.some((g) => g.name.toLowerCase() === name.trim().toLowerCase())) fail('VALIDATION_ERROR', 'Group already exists')
      const g = { id: seed.id('grp'), name: name.trim(), sortOrder: groups.length, projectCount: 0 }
      groups.push(g)
      return g
    },
    groups_rename: ({ id, name }) => {
      const g = groups.find((x) => x.id === id) ?? fail('NOT_FOUND', 'Group not found')
      g.name = name
      return g
    },
    groups_delete: ({ id }) => {
      const i = groups.findIndex((g) => g.id === id)
      if (i >= 0) groups.splice(i, 1)
      for (const p of projects) p.groupIds = p.groupIds.filter((g) => g !== id)
      return null
    },
    tags_list: () => [...new Set(projects.flatMap((p) => p.tags))].sort(),

    scan_roots_list: () => roots,
    scan_roots_add: ({ path }) => {
      if (roots.some((r) => r.path.toLowerCase() === String(path).toLowerCase())) fail('VALIDATION_ERROR', 'Scan root already exists')
      const r = { id: seed.id('root'), path, enabled: true }
      roots.push(r)
      return r
    },
    scan_roots_remove: ({ id }) => {
      const i = roots.findIndex((r) => r.id === id)
      if (i >= 0) roots.splice(i, 1)
      return null
    },
    scan_roots_set_enabled: ({ id, enabled }) => {
      const r = roots.find((x) => x.id === id) ?? fail('NOT_FOUND', 'Scan root not found')
      r.enabled = enabled
      return r
    },

    products_list: () => (syncCounts(), products),
    products_detect: async () => {
      await new Promise((r) => setTimeout(r, 600))
      const reports = products.map((p) => ({ productKey: p.productKey, found: installations.filter((i) => i.productKey === p.productKey).length, error: null }))
      await emit(Events.detectionCompleted, reports)
      return reports
    },
    products_open_download: () => null,
    products_install: async ({ productKey }) => {
      const product = products.find((p) => p.productKey === productKey) ?? fail('NOT_FOUND', 'Unknown product')
      const total = 40_000_000
      for (let d = 0; d <= total; d += 10_000_000) {
        await emit(Events.updateDownloadProgress, { installationId: productKey, downloaded: d, total })
        await new Promise((r) => setTimeout(r, 120))
      }
      const dir = `C:\\Users\\dev\\AppData\\Local\\Programs\\${product.displayName}`
      const inst: InstallationDto = {
        id: seed.id('inst'), productKey, displayName: product.displayName, executablePath: `${dir}\\${product.displayName}.exe`,
        installationPath: dir, version: '1.0.0', architecture: 'x64', channel: 'stable', launchArgs: [], isDefault: true,
        status: 'detected', detectedAt: new Date().toISOString(),
      }
      installations.push(inst)
      syncCounts()
      return installations.filter((i) => i.productKey === productKey)
    },
    installations_list: ({ productKey }) => installations.filter((i) => !productKey || i.productKey === productKey),
    installations_register: ({ productKey, executablePath }) => {
      if (!String(executablePath).toLowerCase().endsWith('.exe')) fail('VALIDATION_ERROR', 'Select an .exe file')
      if (installations.some((i) => i.executablePath.toLowerCase() === executablePath.toLowerCase())) fail('VALIDATION_ERROR', 'Installation already registered')
      const product = products.find((p) => p.productKey === productKey) ?? fail('NOT_FOUND', 'Unknown product')
      const inst: InstallationDto = {
        id: seed.id('inst'), productKey, displayName: product.displayName, executablePath,
        installationPath: executablePath.split('\\').slice(0, -1).join('\\'), version: null, architecture: 'x64', channel: 'stable',
        launchArgs: [], isDefault: !installations.some((i) => i.productKey === productKey), status: 'registered', detectedAt: null,
      }
      installations.push(inst)
      return inst
    },
    installations_rename: ({ id, name }) => {
      if (!name?.trim()) fail('VALIDATION_ERROR', 'Name is required')
      const i = installation(id)
      i.displayName = name.trim()
      return i
    },
    installations_set_default: ({ id }) => {
      const target = installation(id)
      for (const i of installations) if (i.productKey === target.productKey) i.isDefault = i.id === id
      return target
    },
    installations_set_launch_args: ({ id, args }) => ((installation(id).launchArgs = args), installation(id)),
    installations_remove: ({ id }) => {
      installations = installations.filter((i) => i.id !== id)
      updates = updates.filter((u) => u.installationId !== id)
      return null
    },
    installations_launch: ({ installationId, projectId }) => launch(installationId, projectId ?? null),
    installations_reorder: ({ ids }) => {
      const rank = new Map((ids as string[]).map((id, i) => [id, i]))
      installations = [...installations].sort((a, b) => (rank.get(a.id) ?? 1e9) - (rank.get(b.id) ?? 1e9))
      return null
    },
    installations_run_as_admin: () => null,
    installations_reveal: () => null,
    installations_uninstall: ({ id }) => {
      installations = installations.filter((i) => i.id !== id)
      updates = updates.filter((u) => u.installationId !== id)
      return 'removed'
    },

    updates_get_status: () => updates,
    updates_check: async () => {
      await new Promise((r) => setTimeout(r, 700))
      updates = seed.seedUpdates(installations)
      await emit(Events.updateCheckCompleted, updates)
      return updates
    },
    updates_install: async ({ installationId }) => {
      const u = updates.find((x) => x.installationId === installationId) ?? fail('NOT_FOUND', 'No update status')
      if (!u.canInstall) fail('UNSUPPORTED_CAPABILITY', 'This installation must be updated manually')
      const total = 80_000_000
      for (let d = 0; d <= total; d += 16_000_000) {
        await emit(Events.updateDownloadProgress, { installationId, downloaded: d, total })
        await new Promise((r) => setTimeout(r, 150))
      }
      const inst = installation(installationId)
      inst.version = u.availableVersion
      u.installedVersion = u.availableVersion
      u.status = 'up_to_date'
      u.canInstall = false
      return u
    },
    popup_dialog_open: () => null,
    toolbox_update_check: () => ({ currentVersion: '0.1.0', availableVersion: '0.2.0', notes: null, date: null, canInstall: true }),
    // The real command restarts the app and never returns.
    toolbox_update_install: () => null,

    wsl_distros: () => ['Ubuntu'],
    settings_get: () => settings,
    settings_update: ({ settings: next }: { settings: SettingsDto }) => {
      if (next.updates.checkIntervalHours < 1) fail('VALIDATION_ERROR', 'Check interval must be at least 1 hour')
      settings = JSON.parse(JSON.stringify(next))
      return settings
    },
    storage_info: () => ({ dataDir: 'C:\\Users\\dev\\AppData\\Roaming\\OpenIDEAToolbox', databasePath: 'C:\\Users\\dev\\AppData\\Roaming\\OpenIDEAToolbox\\database\\toolbox.db', logsDir: 'C:\\Users\\dev\\AppData\\Roaming\\OpenIDEAToolbox\\logs' }),
    storage_backup: ({ path }) => path,

    // Plugin commands used by the UI.
    'plugin:dialog|open': () => 'D:\\Work\\new-project',
  }

  return {
    handlers,
    install() {
      mockIPC((cmd, args) => {
        const handler = handlers[cmd]
        if (!handler) fail('UNSUPPORTED_CAPABILITY', `Mock backend has no command ${cmd}`)
        return handler((args ?? {}) as Args)
      }, { shouldMockEvents: true })
    },
  }
}

