<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useEventListener, useResizeObserver } from '@vueuse/core'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft, RefreshCw, Search, Settings, X } from 'lucide-vue-next'
import { Toaster } from 'vue-sonner'
import 'vue-sonner/style.css'
import { useTheme } from '@/composables/useTheme'
import { useLaunchFeedback } from '@/composables/useLaunchFeedback'
import { useProjectStore } from '@/features/projects/store'
import { useScanStore } from '@/features/projects/scanStore'
import { useUpdateStore } from '@/features/updates/store'
import { useProductStore } from '@/features/products/store'
import { useSettingsStore } from '@/features/settings/store'
import { DEFAULT_ICON } from '@/lib/icons'
import { hidePopup } from '@/lib/window'
import { Events, useTauriEvent } from '@/lib/events'
import { projectsApi } from '@/features/projects/api'
import type { UpdateStatusDto } from '@/types/dto'
import Button from '@/components/ui/Button.vue'
import LogoMark from '@/components/popup/LogoMark.vue'
import GlobalContextMenu from '@/components/popup/GlobalContextMenu.vue'
import EnvironmentSwitcher from '@/components/popup/EnvironmentSwitcher.vue'

/** Compact tray popup: header, Tools/Projects tabs, settings as a sub-page. */
const { isDark } = useTheme()
const route = useRoute()
const router = useRouter()
const projects = useProjectStore()
const scan = useScanStore()
const updates = useUpdateStore()
const productStore = useProductStore()
const settings = useSettingsStore()
useLaunchFeedback()

const searchOpen = ref(false)
const search = ref('')
const searchInput = ref<HTMLInputElement | null>(null)
const inSettings = computed(() => route.name === 'settings')
const tabs = [
  { name: 'tools', label: 'tabs.tools' },
  { name: 'projects', label: 'tabs.projects' },
]

async function toggleSearch() {
  searchOpen.value = !searchOpen.value
  if (!searchOpen.value) search.value = ''
  else {
    await nextTick()
    searchInput.value?.focus()
  }
}

watch(() => route.name, () => {
  searchOpen.value = false
  search.value = ''
})

// Startup detection can finish before the UI listens for it; reading again on open is cheap.
// Listing projects also re-reads each Git branch, which may have changed since the popup closed.
useEventListener(window, 'focus', () => {
  productStore.load()
  projects.load()
})

useEventListener(window, 'keydown', (e: KeyboardEvent) => {
  if (e.key === 'Escape') {
    if (searchOpen.value) toggleSearch()
    else if (inSettings.value) router.back()
    else hidePopup()
  } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f' && !inSettings.value) {
    e.preventDefault()
    if (!searchOpen.value) toggleSearch()
  } else if (startsSearch(e)) {
    // Typing anywhere in a list starts the search with that character.
    e.preventDefault()
    search.value += e.key
    if (!searchOpen.value) toggleSearch()
    else searchInput.value?.focus()
  }
})

/** A printable key typed outside a field, menu or dialog, on a tab that has a search. */
function startsSearch(e: KeyboardEvent) {
  if (inSettings.value || e.key.length !== 1 || e.key === ' ' || e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return false
  const target = e.target as HTMLElement | null
  if (target?.closest('input, textarea, select, [contenteditable="true"]')) return false
  return !document.querySelector('[role="menu"], [role="dialog"], [role="alertdialog"], [role="listbox"]')
}

/** Sliding underline under the active tab. */
const tabBar = ref<HTMLElement | null>(null)
const indicator = ref({ left: 0, width: 0, ready: false })
function placeIndicator() {
  const el = tabBar.value?.querySelector<HTMLElement>('[data-active="true"]')
  if (el) indicator.value = { left: el.offsetLeft + 10, width: el.offsetWidth - 20, ready: true }
}
watch(() => [route.name, searchOpen.value], () => nextTick(placeIndicator))
useResizeObserver(tabBar, placeIndicator)

// Projects opened in OpenIDEA are imported by the backend; reload when that happens.
useTauriEvent(Events.projectsChanged, () => projects.load())
useTauriEvent(Events.installationsChanged, () => productStore.load())
// Background jobs (startup detection, scheduled update checks) report their results here.
useTauriEvent(Events.detectionCompleted, () => productStore.load())
useTauriEvent<UpdateStatusDto[]>(Events.updateCheckCompleted, (statuses) => (updates.statuses = statuses))

/**
 * The popup was hidden: close menus, context menus and dialogs so it opens clean next time.
 * Each Escape closes the topmost layer, the same way the keyboard would.
 */
useTauriEvent(Events.popupHidden, async () => {
  for (let i = 0; i < 4 && document.querySelector('[role="menu"], [role="dialog"], [role="alertdialog"], [role="listbox"]'); i++) {
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    ;(document.activeElement as HTMLElement | null)?.blur()
    await nextTick()
  }
})

async function refreshAll() {
  const imported = await projectsApi.importRecent()
  if (imported.success && imported.data > 0) await projects.load()
  await updates.check()
}

onMounted(() => {
  nextTick(placeIndicator)
  scan.init(() => projects.load())
  updates.load()
  updates.checkToolbox()
  settings.load()
})
</script>

<template>
  <div class="flex h-full flex-col">
    <header class="flex h-[60px] shrink-0 items-center gap-3 pr-3 pl-5" data-tauri-drag-region>
      <template v-if="inSettings">
        <button class="icon-btn -ml-2" :aria-label="$t('common.back')" @click="router.back()"><ArrowLeft class="size-[18px]" /></button>
        <span class="text-[16px] font-semibold tracking-[-0.02em]" data-tauri-drag-region>{{ $t('nav.settings') }}</span>
      </template>
      <template v-else>
        <LogoMark :icon="settings.settings?.general.icon ?? DEFAULT_ICON" class="size-[30px] shrink-0" data-tauri-drag-region />
        <div class="flex flex-col leading-none" data-tauri-drag-region>
          <span class="text-[10.5px] font-medium tracking-[0.01em] text-fg-muted" data-tauri-drag-region>OpenIDEA</span>
          <span class="mt-[3px] text-[18px] font-bold tracking-[-0.03em]" data-tauri-drag-region>Toolbox</span>
        </div>
      </template>
      <div class="ml-auto flex items-center gap-0.5">
        <EnvironmentSwitcher v-if="route.name === 'projects'" class="mr-1" />
        <button v-if="!inSettings" class="icon-btn" :aria-label="$t('updates.check')" :title="$t('updates.check')" @click="refreshAll()">
          <RefreshCw class="size-4" :class="updates.checking && 'animate-spin'" />
        </button>
        <RouterLink v-if="!inSettings" to="/settings" class="icon-btn" :aria-label="$t('nav.settings')" :title="$t('nav.settings')">
          <Settings class="size-4" />
        </RouterLink>
      </div>
    </header>

    <div v-if="!inSettings" ref="tabBar" class="panel relative mx-3 mb-2.5 flex h-[42px] shrink-0 items-center px-1.5">
      <Transition name="view" mode="out-in">
        <div v-if="!searchOpen" class="flex h-full items-center">
          <RouterLink
            v-for="t in tabs"
            :key="t.name"
            :to="`/${t.name}`"
            :data-active="route.name === t.name"
            class="flex h-full items-center gap-1.5 px-3 text-[13.5px] font-medium text-fg-muted transition-colors duration-200 hover:text-fg"
            active-class="!text-fg"
          >
            {{ $t(t.label) }}
            <span v-if="t.name === 'tools' && updates.available.length" class="grid h-4 min-w-4 place-items-center rounded-full bg-accent px-1 text-[10px] font-bold text-white">
              {{ updates.available.length }}
            </span>
          </RouterLink>
        </div>
        <div v-else class="flex h-full flex-1 items-center gap-2 pl-2.5">
          <Search class="size-4 shrink-0 text-fg-faint" />
          <input
            ref="searchInput"
            v-model="search"
            class="h-full flex-1 bg-transparent text-[13.5px] outline-none placeholder:text-fg-faint"
            :placeholder="route.name === 'projects' ? $t('common.search') : $t('tools.search')"
            :aria-label="$t('common.search')"
          />
        </div>
      </Transition>
      <span
        v-if="!searchOpen"
        class="pointer-events-none absolute bottom-[5px] h-[2px] rounded-full bg-fg transition-[left,width,opacity] duration-300 ease-[var(--ease-ios)]"
        :style="{ left: `${indicator.left}px`, width: `${indicator.width}px`, opacity: indicator.ready ? 1 : 0 }"
      />
      <button class="icon-btn ml-auto" :aria-label="$t('common.search')" @click="toggleSearch">
        <X v-if="searchOpen" class="size-4" /><Search v-else class="size-4" />
      </button>
    </div>

    <div
      v-if="!inSettings && updates.toolbox?.availableVersion"
      class="panel mx-3 mb-2.5 flex shrink-0 items-center gap-2 py-2 pr-2 pl-3.5 text-[12.5px]"
      role="status"
    >
      <span class="min-w-0 flex-1 truncate">
        <span class="font-medium">{{ $t('updates.toolboxAvailable', { v: updates.toolbox.availableVersion }) }}</span>
        <span v-if="!updates.toolbox.canInstall" class="text-fg-muted"> · {{ $t('updates.toolboxManaged') }}</span>
      </span>
      <Button v-if="updates.toolbox.canInstall" variant="primary" size="sm" :disabled="updates.installingToolbox" @click="updates.installToolbox()">
        {{ updates.installingToolbox ? $t('updates.installing') : $t('updates.toolboxRestart') }}
      </Button>
    </div>

    <main class="min-h-0 flex-1 px-3 pb-3">
      <RouterView v-slot="{ Component }" :search="search">
        <Transition name="view" mode="out-in">
          <!-- Tabs stay mounted: switching back does not rebuild long lists. -->
          <KeepAlive :max="4">
            <component :is="Component" :search="search" />
          </KeepAlive>
        </Transition>
      </RouterView>
    </main>
    <Toaster
      :theme="isDark ? 'dark' : 'light'"
      position="bottom-center"
      :offset="14"
      :gap="8"
      :visible-toasts="3"
      :duration="5000"
      close-button
      expand
      class="toaster"
    />
    <GlobalContextMenu />
  </div>
</template>
