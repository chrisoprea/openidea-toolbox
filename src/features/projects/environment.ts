import { defineStore } from 'pinia'
import { computed, ref, watch } from 'vue'
import { call } from '@/lib/ipc'
import type { ProjectDto } from '@/types/dto'
import { isWindows } from '@/lib/platform'

/**
 * Where projects live: everything recent, this machine, one WSL distribution (`wsl:Ubuntu`),
 * one SSH host (`ssh:<config>`) or dev containers.
 */
export type ProjectEnvironment = 'recents' | 'local' | 'devcontainers' | `wsl:${string}` | `ssh:${string}`

const KEY = 'toolbox.environment'

/** The environment switcher in the header, like Toolbox's Recents / Local / SSH. */
export const useEnvironmentStore = defineStore('environment', () => {
  const current = ref<ProjectEnvironment>((localStorage.getItem(KEY) as ProjectEnvironment | null) ?? 'local')
  const distros = ref<string[]>([])
  watch(current, (v) => localStorage.setItem(KEY, v))

  async function loadDistros() {
    if (!isWindows) return // WSL exists only on Windows.
    const r = await call<string[]>('wsl_distros')
    if (r.success) distros.value = r.data
  }

  /** Installed distros plus any a stored project still points at. */
  function allDistros(projects: ProjectDto[]) {
    if (!isWindows) return []
    const seen = new Set(distros.value)
    for (const p of projects) if (p.wslDistro) seen.add(p.wslDistro)
    return [...seen]
  }

  /** SSH configurations that have projects. */
  function sshHosts(projects: ProjectDto[]) {
    return [...new Set(projects.filter((p) => p.remote?.kind === 'ssh').map((p) => p.remote!.authority))]
  }

  const hasDevContainers = (projects: ProjectDto[]) => projects.some((p) => p.remote?.kind === 'devContainer')

  const wslDistro = computed(() => (current.value.startsWith('wsl:') ? current.value.slice(4) : null))
  const sshHost = computed(() => (current.value.startsWith('ssh:') ? current.value.slice(4) : null))

  function matches(p: ProjectDto) {
    switch (current.value) {
      case 'recents':
        return p.lastOpenedAt !== null
      case 'local':
        return p.wslDistro === null && p.remote === null
      case 'devcontainers':
        return p.remote?.kind === 'devContainer'
    }
    if (wslDistro.value) return p.wslDistro === wslDistro.value
    return p.remote?.kind === 'ssh' && p.remote.authority === sshHost.value
  }

  return { current, distros, wslDistro, sshHost, loadDistros, allDistros, sshHosts, hasDevContainers, matches }
})

/** Short label of an environment, as shown in the switcher and on project badges. */
export function environmentLabel(env: ProjectEnvironment, t: (key: string) => string) {
  if (env === 'recents') return t('environment.recents')
  if (env === 'local') return t('environment.local')
  if (env === 'devcontainers') return t('environment.devContainers')
  return env.startsWith('wsl:') ? `WSL · ${env.slice(4)}` : `SSH · ${env.slice(4)}`
}
