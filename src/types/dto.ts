import type { IconKey } from '@/lib/icons'

/** IPC DTOs. Mirrors Rust `application/dto` (camelCase). Keep in sync with docs/ipc.md. */

export type Id = string
export type IsoDate = string

export interface Page<T> {
  items: T[]
  total: number
  nextCursor: string | null
}

// ---------- Projects ----------
export interface ProjectDto {
  id: Id
  name: string
  path: string
  projectType: string | null
  description: string | null
  technologies: string[]
  tags: string[]
  groupIds: Id[]
  isFavorite: boolean
  isPinned: boolean
  gitRemoteUrl: string | null
  gitBranch: string | null
  missing: boolean
  lastOpenedAt: IsoDate | null
  /** Product the project was last opened with, if known. */
  lastProductKey: string | null
  /** WSL distribution the project lives in, when its path is under \wsl.localhost. */
  wslDistro: string | null
  /** SSH / dev container project; `path` is then its location (`ssh://config/srv/app`). */
  remote: RemoteDto | null
  createdAt: IsoDate
}

export type ProjectSort = 'name' | 'lastOpened' | 'dateAdded'

export interface ProjectQuery {
  search?: string
  technology?: string | null
  groupId?: Id | null
  tag?: string | null
  favoritesOnly?: boolean
  sort?: ProjectSort
  cursor?: string | null
  limit?: number
}

export interface ProjectUpdate {
  id: Id
  name?: string
  description?: string | null
  tags?: string[]
  groupIds?: Id[]
}

export interface GroupDto {
  id: Id
  name: string
  sortOrder: number
  projectCount: number
}

export interface ScanRootDto {
  id: Id
  path: string
  enabled: boolean
}

export interface ScanProgress {
  scanId: Id
  visitedDirs: number
  found: number
  currentPath: string
}

export interface ScanResult {
  scanId: Id
  added: number
  updated: number
  missing: number
  cancelled: boolean
  durationMs: number
}

// ---------- Products & installations ----------
export type CapabilityKey =
  | 'installation_discovery' | 'version_detection' | 'launch' | 'project_association'
  | 'update_check' | 'update_install' | 'recent_projects' | 'remote_projects'

export interface ProductDto {
  id: Id
  productKey: string
  displayName: string
  description: string
  capabilities: CapabilityKey[]
  /** Technologies whose projects this product is offered for; empty = not project-based. */
  projectTechnologies: string[]
  installationCount: number
  /** Official download page (latest release); null when the product publishes none. */
  downloadUrl: string | null
}

export type InstallationStatus = 'detected' | 'registered' | 'missing'

export interface InstallationDto {
  id: Id
  productKey: string
  displayName: string
  executablePath: string
  installationPath: string
  version: string | null
  architecture: string | null
  channel: string | null
  launchArgs: string[]
  isDefault: boolean
  status: InstallationStatus
  detectedAt: IsoDate | null
}

export interface DetectionReport {
  productKey: string
  found: number
  error: string | null
}

export interface LaunchAccepted {
  launchId: Id
}

export interface ProcessEvent {
  launchId: Id
  installationId: Id
  projectId: Id | null
  ok: boolean
  pid: number | null
  message: string | null
}

// ---------- Updates ----------
export type UpdateStatusKind = 'up_to_date' | 'available' | 'unknown_version' | 'error'

export interface UpdateStatusDto {
  installationId: Id
  productKey: string
  displayName: string
  installedVersion: string | null
  availableVersion: string | null
  channel: string
  releaseDate: IsoDate | null
  releaseNotes: string | null
  releaseUrl: string | null
  canInstall: boolean
  status: UpdateStatusKind
  checkedAt: IsoDate
}

export interface ToolboxUpdateDto {
  currentVersion: string
  availableVersion: string | null
  notes: string | null
  date: IsoDate | null
  canInstall: boolean
}

export interface DownloadProgress {
  installationId: Id
  downloaded: number
  total: number | null
}

// ---------- Settings ----------
export interface SettingsDto {
  general: {
    theme: 'light' | 'dark' | 'system'
    icon: IconKey
    language: 'en'
    launchAtStartup: boolean
    minimizeToTray: boolean
    notifications: boolean
  }
  workspace: {
    excludedDirectories: string[]
    autoScan: boolean
    scanIntervalHours: number
    nestedProjects: boolean
  }
  ide: {
    defaultProductKey: string
  }
  updates: {
    autoCheck: boolean
    checkIntervalHours: number
    channel: 'stable' | 'nightly'
    notify: boolean
  }
}

export interface StorageInfo {
  dataDir: string
  databasePath: string
  logsDir: string
}

export interface RemoteDto {
  kind: 'ssh' | 'devContainer'
  /** SSH configuration id, or the dev container's local folder. */
  authority: string
  path: string
}
