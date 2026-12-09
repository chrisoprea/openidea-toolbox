<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useEventListener } from '@vueuse/core'
import { useI18n } from 'vue-i18n'
import { Box, ChevronDown, History, Monitor, Server, SquareTerminal } from 'lucide-vue-next'
import Menu from '@/components/ui/Menu.vue'
import { separator, type MenuEntry } from '@/components/ui/menu'
import { environmentLabel, useEnvironmentStore, type ProjectEnvironment } from '@/features/projects/environment'
import { useProjectStore } from '@/features/projects/store'
import { shortcut } from '@/lib/platform'

/** Header switcher between where projects live: Recents, Local, WSL distros, SSH hosts, dev containers (Alt+1…). */
const env = useEnvironmentStore()
const projects = useProjectStore()
const { t } = useI18n()

onMounted(() => env.loadDistros())

/** Alt+N targets, in menu order. */
const targets = computed<ProjectEnvironment[]>(() => [
  'local',
  ...env.allDistros(projects.items).map((d) => `wsl:${d}` as const),
  ...env.sshHosts(projects.items).map((h) => `ssh:${h}` as const),
  ...(env.hasDevContainers(projects.items) ? (['devcontainers'] as const) : []),
])

const iconOf = (e: ProjectEnvironment) =>
  e === 'recents' ? History : e === 'local' ? Monitor : e === 'devcontainers' ? Box : e.startsWith('ssh:') ? Server : SquareTerminal

const label = computed(() => environmentLabel(env.current, t))
const icon = computed(() => iconOf(env.current))

const items = computed<MenuEntry[]>(() => [
  { label: t('environment.recents'), icon: History, action: () => (env.current = 'recents') },
  separator,
  ...targets.value.map((target, i) => ({
    label: environmentLabel(target, t),
    icon: iconOf(target),
    shortcut: i < 9 ? shortcut(`Alt+${i + 1}`) : undefined,
    action: () => (env.current = target),
  })),
])

useEventListener(window, 'keydown', (e: KeyboardEvent) => {
  if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return
  // The digit's key code: on macOS Option+1 types `¡`.
  const n = Number(/^Digit(\d)$/.exec(e.code)?.[1])
  const target = targets.value[n - 1]
  if (!Number.isInteger(n) || !target) return
  e.preventDefault()
  env.current = target
})
</script>

<template>
  <Menu :items="items">
    <button
      class="flex h-8 items-center gap-1.5 rounded-[8px] px-2 text-[13px] font-medium text-fg-muted transition-colors hover:bg-fill hover:text-fg"
      :aria-label="t('environment.switch')"
      data-testid="environment-switcher"
    >
      <component :is="icon" class="size-4" />
      <span class="max-w-[9rem] truncate">{{ label }}</span>
      <ChevronDown class="size-3.5" />
    </button>
  </Menu>
</template>
