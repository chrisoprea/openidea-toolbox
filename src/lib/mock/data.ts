import type {
  GroupDto, InstallationDto, ProductDto, ProjectDto, ScanRootDto, SettingsDto, UpdateStatusDto,
} from '@/types/dto'

const day = 86_400_000
const ago = (ms: number) => new Date(Date.now() - ms).toISOString()

let seq = 0
export const id = (prefix: string) => `${prefix}-${(++seq).toString().padStart(4, '0')}`

export function seedProjects(): ProjectDto[] {
  const base: [string, string, string[], string | null][] = [
    ['open-toolbox', 'D:\\Rust\\open-toolbox', ['Rust', 'Node.js', 'Git'], 'https://github.com/example/open-toolbox'],
    ['billing-api', 'D:\\Work\\billing-api', ['Laravel', 'PHP', 'Composer', 'Git'], 'https://github.com/example/billing-api'],
    ['web-dashboard', 'D:\\Work\\web-dashboard', ['Node.js', 'Git'], null],
    ['inventory-service', 'D:\\Work\\inventory-service', ['.NET', 'Git'], null],
    ['ml-experiments', 'C:\\Development\\ml-experiments', ['Python'], null],
    ['edge-proxy', 'C:\\Development\\edge-proxy', ['Go', 'Git'], null],
    ['legacy-erp', 'D:\\Work\\legacy-erp', ['Maven', 'Git'], null],
    ['dotfiles', '\\\\wsl.localhost\\Ubuntu\\home\\dev\\dotfiles', ['Git'], null],
    ['firmware-tools', 'C:\\Development\\firmware-tools', ['CMake'], null],
  ]
  return base.map(([name, path, technologies, remote], i) => ({
    id: id('prj'),
    name,
    path,
    projectType: technologies[0] ?? null,
    description: null,
    technologies,
    tags: i % 3 === 0 ? ['client'] : [],
    groupIds: [],
    isFavorite: i < 2,
    isPinned: i === 0,
    gitRemoteUrl: remote,
    gitBranch: !technologies.includes('Git') ? null : name === 'dotfiles' ? 'feature/add-user-settings-page' : 'main',
    missing: false,
    lastOpenedAt: i < 5 ? ago(i * day + 3_600_000) : null,
    lastProductKey: i < 5 ? (i === 1 ? 'crabcraft' : 'openidea') : null,
    remote: path.startsWith('ssh://')
      ? { kind: 'ssh' as const, authority: path.slice(6).split('/')[0] ?? '', path: path.slice(6 + (path.slice(6).split('/')[0] ?? '').length) }
      : null,
    wslDistro: path.startsWith('\\\\wsl.localhost\\') ? (path.split('\\')[3] ?? null) : null,
    createdAt: ago((30 - i) * day),
  }))
}

export const seedGroups = (): GroupDto[] => [
  { id: id('grp'), name: 'Clients', sortOrder: 0, projectCount: 0 },
  { id: id('grp'), name: 'Internal', sortOrder: 1, projectCount: 0 },
]

export const seedRoots = (): ScanRootDto[] => [
  { id: id('root'), path: 'D:\\Work', enabled: true },
  { id: id('root'), path: 'C:\\Development', enabled: true },
]

export const seedProducts = (): ProductDto[] => [
  {
    id: 'p-openidea', productKey: 'openidea', displayName: 'OpenIDEA', description: 'The IDE you know, rebuilt in Rust.',
    capabilities: ['installation_discovery', 'version_detection', 'launch', 'project_association', 'update_check', 'update_install'],
    projectTechnologies: [], installationCount: 0, downloadUrl: 'https://github.com/l0ng-ai/openidea/releases/latest',
  },
  {
    id: 'p-datacraft', productKey: 'datacraft', displayName: 'DataCraft', description: 'Database client for SQL and NoSQL engines.',
    capabilities: ['installation_discovery', 'version_detection', 'launch', 'update_check'],
    projectTechnologies: [], installationCount: 0, downloadUrl: 'https://github.com/javy-fernandez/datacraft/releases/latest',
  },
  {
    id: 'p-dotcraft', productKey: 'dotcraft', displayName: 'DotCraft', description: 'Native IDE for .NET and C#.',
    capabilities: ['installation_discovery', 'version_detection', 'launch', 'project_association', 'update_check'],
    projectTechnologies: ['.NET'], installationCount: 0, downloadUrl: 'https://github.com/javy-fernandez/dotcraft/releases/latest',
  },
  {
    id: 'p-crabcraft', productKey: 'crabcraft', displayName: 'CrabCraft', description: 'Native IDE for Rust.',
    capabilities: ['installation_discovery', 'version_detection', 'launch', 'project_association', 'update_check', 'update_install'],
    projectTechnologies: ['Rust'], installationCount: 0, downloadUrl: 'https://github.com/RafaelMendes1407/CrabCraft/releases/latest',
  },
]

export const seedInstallations = (): InstallationDto[] => [
  {
    id: id('inst'), productKey: 'openidea', displayName: 'OpenIDEA', executablePath: 'C:\\Users\\dev\\AppData\\Local\\OpenIDEA\\openidea.exe',
    installationPath: 'C:\\Users\\dev\\AppData\\Local\\OpenIDEA', version: '0.1.57', architecture: 'x64', channel: 'stable',
    launchArgs: [], isDefault: true, status: 'detected', detectedAt: ago(day),
  },
  {
    id: id('inst'), productKey: 'openidea', displayName: 'OpenIDEA Nightly', executablePath: 'D:\\Tools\\OpenIDEA-nightly\\openidea.exe',
    installationPath: 'D:\\Tools\\OpenIDEA-nightly', version: '0.1.59-nightly.20261207', architecture: 'x64', channel: 'nightly',
    launchArgs: [], isDefault: false, status: 'registered', detectedAt: ago(day),
  },
  {
    id: id('inst'), productKey: 'crabcraft', displayName: 'CrabCraft', executablePath: 'C:\\Users\\dev\\AppData\\Local\\Programs\\CrabCraft\\CrabCraft.exe',
    installationPath: 'C:\\Users\\dev\\AppData\\Local\\Programs\\CrabCraft', version: '0.6.0', architecture: 'x64', channel: 'stable',
    launchArgs: [], isDefault: true, status: 'detected', detectedAt: ago(day),
  },
]

export function seedUpdates(installations: InstallationDto[]): UpdateStatusDto[] {
  const latest: Record<string, [string, boolean]> = { openidea: ['0.1.58', true], crabcraft: ['0.7.0', true], dotcraft: ['0.8.0', false], datacraft: ['0.22.0', false] }
  return installations.map((i) => {
    const [available, canInstall] = latest[i.productKey] ?? [null, false]
    const nightly = i.channel === 'nightly'
    const availableVersion = nightly ? '0.1.59-nightly.20261207' : available
    return {
      installationId: i.id, productKey: i.productKey, displayName: i.displayName,
      installedVersion: i.version, availableVersion, channel: i.channel ?? 'stable',
      releaseDate: ago(2 * day),
      releaseNotes: '## Highlights\n\n- Faster project indexing\n- Fixed debugger attach on Windows\n- Plugin index refresh',
      releaseUrl: `https://github.com/example/${i.productKey}/releases`,
      canInstall: canInstall && availableVersion !== i.version,
      status: availableVersion === i.version ? 'up_to_date' : 'available',
      checkedAt: new Date().toISOString(),
    }
  })
}

export const defaultSettings = (): SettingsDto => ({
  general: { theme: 'system', icon: 'lid-cube', language: 'en', launchAtStartup: false, minimizeToTray: true, notifications: true },
  workspace: {
    excludedDirectories: ['node_modules', 'vendor', '.git', 'target', 'dist', 'build', '.next', '.nuxt', '.venv'],
    autoScan: false, scanIntervalHours: 24, nestedProjects: false,
  },
  ide: { defaultProductKey: 'openidea' },
  updates: { autoCheck: true, checkIntervalHours: 24, channel: 'stable', notify: true },
})
