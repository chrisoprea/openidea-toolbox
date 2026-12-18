<script setup lang="ts">
import { useEnvironmentStore } from './environment'
import { computed, onActivated, onMounted, ref, watch } from 'vue'
import { Container, FolderPlus, GitBranch, MoreVertical, Pin, Radar, Server, SquareTerminal, Star } from 'lucide-vue-next'
import ConfirmDialog from '@/components/ui/ConfirmDialog.vue'
import Menu from '@/components/ui/Menu.vue'
import ContextMenu from '@/components/ui/ContextMenu.vue'
import ProductIcon from '@/components/popup/ProductIcon.vue'
import Section from '@/components/popup/Section.vue'
import { useDropFolders } from '@/composables/useDropFolders'
import { pickFolder } from '@/lib/dialogs'
import { relativeTime } from '@/lib/utils'
import { useProductStore } from '@/features/products/store'
import type { ProjectDto } from '@/types/dto'
import { displayPath, splitBranch } from './display'
import EditProjectDialog from './components/EditProjectDialog.vue'
import ScanBanner from './components/ScanBanner.vue'
import { useScanStore } from './scanStore'
import { useProjectStore } from './store'
import { useProjectActions } from './useProjectActions'

const props = defineProps<{ search: string }>()
const store = useProjectStore()
const scan = useScanStore()
const products = useProductStore()

const editing = ref<ProjectDto | null>(null)
const editOpen = ref(false)
const removing = ref<ProjectDto | null>(null)
const removeOpen = ref(false)
const { menu } = useProjectActions({
  edit: (p) => ((editing.value = p), (editOpen.value = true)),
  remove: (p) => ((removing.value = p), (removeOpen.value = true)),
})

watch(() => props.search, (s) => (store.filters.search = s), { immediate: true })
store.filters.sort = 'lastOpened'

const env = useEnvironmentStore()
const visible = computed(() => store.items.filter(env.matches))
const pinned = computed(() => visible.value.filter((p) => p.isPinned || p.isFavorite))
const others = computed(() => visible.value.filter((p) => !p.isPinned && !p.isFavorite))

/** Icon of the product that opens the project: the one it was last opened with, if installed. */
const openWith = (p: ProjectDto) =>
  (p.lastProductKey && products.installationsOf(p.lastProductKey).length ? p.lastProductKey : null) ??
  products.launchTargets(p)[0]?.product.productKey ??
  'openidea'

/** Row under the pointer or focus, and the row whose ⋮ menu is open. */
const activeRow = ref<string | null>(null)
const openRow = ref<string | null>(null)

/** One right-click menu for the whole list, built for the clicked row. */
function rowMenu(target: Element) {
  const id = target.closest<HTMLElement>('[data-project]')?.dataset.project
  const p = id ? store.items.find((x) => x.id === id) : undefined
  return p ? menu(p) : null
}

async function add() {
  const path = await pickFolder('Add project')
  if (path) await store.register(path)
}

const { dragging } = useDropFolders(async (paths) => {
  for (const path of paths) await store.register(path)
})

onMounted(() => {
  store.load()
  if (!products.products.length) products.load()
})
// Kept alive between tab switches: refresh quietly, the current list stays on screen.
let firstActivation = true
onActivated(() => {
  if (firstActivation) return void (firstActivation = false)
  store.load()
})
</script>

<template>
  <div class="relative flex h-full flex-col gap-2.5">
    <ScanBanner />
    <ContextMenu :resolve="rowMenu">
    <div class="scroll-area -mr-2 flex min-h-0 flex-1 flex-col gap-2.5 pr-0.5">
      <template v-for="block in [{ key: 'pinned', items: pinned }, { key: 'all', items: others }]" :key="block.key">
        <Section v-if="block.items.length" :title="$t(`projects.sections.${block.key}`)" :collapsible="block.key === 'all'">
          <TransitionGroup name="list" tag="div">
            <div
              v-for="p in block.items"
              :key="p.id"
              :data-project="p.id"
              class="row group flex cursor-default items-center gap-3 px-2.5 py-2"
              :class="p.missing && 'opacity-45'"
              tabindex="0"
              :title="p.path"
              @click="store.open(p)"
              @keydown.enter="store.open(p)"
              @pointerenter="activeRow = p.id"
              @focusin="activeRow = p.id"
            >
              <ProductIcon :product-key="openWith(p)" :size="34" />
              <div class="min-w-0 flex-1">
                <!-- The name never shrinks below its share; a long branch gives way first. -->
                <div class="flex min-w-0 items-center gap-1.5">
                  <Pin v-if="p.isPinned" class="size-3 shrink-0 rotate-45 text-accent" />
                  <span class="text-title max-w-[65%] shrink-0 truncate">{{ p.name }}</span>
                  <span
                    v-if="p.gitBranch"
                    class="flex min-w-0 items-center gap-0.5 rounded-[5px] bg-fill px-1.5 py-px text-[11px] font-medium text-fg-muted"
                    :title="p.gitBranch"
                    data-testid="branch-badge"
                  >
                    <GitBranch class="size-2.5 shrink-0" />
                    <span class="flex min-w-0">
                      <span class="truncate">{{ splitBranch(p.gitBranch)[0] }}</span>
                      <span class="shrink-0">{{ splitBranch(p.gitBranch)[1] }}</span>
                    </span>
                  </span>
                </div>
                <div class="text-sub mt-[3px] flex min-w-0 items-center gap-1">
                  <span
                    v-if="p.wslDistro"
                    class="flex shrink-0 items-center gap-0.5 font-medium text-fg-muted"
                    :title="$t('projects.wsl', { distro: p.wslDistro })"
                    data-testid="wsl-badge"
                  ><SquareTerminal class="size-3" />{{ p.wslDistro }}</span>
                  <span
                    v-else-if="p.remote"
                    class="flex shrink-0 items-center gap-0.5 font-medium text-fg-muted"
                    data-testid="remote-badge"
                  >
                    <component :is="p.remote.kind === 'ssh' ? Server : Container" class="size-3" />
                    {{ p.remote.kind === 'ssh' ? p.remote.authority : $t('environment.devContainer') }}
                  </span>
                  <span v-if="p.wslDistro || p.remote" class="shrink-0 text-fg-faint">·</span>
                  <span class="truncate">{{ displayPath(p) }}</span>
                </div>
              </div>
              <span class="text-[11.5px] whitespace-nowrap text-fg-faint group-hover:hidden">{{ relativeTime(p.lastOpenedAt) }}</span>
              <div class="hidden items-center group-hover:flex has-[[data-state=open]]:flex">
                <button class="icon-btn" :aria-label="$t('projects.actions.favorite')" @click.stop="store.toggleFavorite(p)">
                  <Star class="size-[15px]" :class="p.isFavorite && 'fill-amber-400 text-amber-400'" />
                </button>
                <!-- Mounted only for the row under the pointer/focus: 120 dropdowns are costly. -->
                <Menu v-if="activeRow === p.id || openRow === p.id" :items="menu(p)" @update:open="openRow = $event ? p.id : null">
                  <button class="icon-btn" :aria-label="$t('projects.actionsLabel')" @click.stop>
                    <MoreVertical class="size-4" />
                  </button>
                </Menu>
              </div>
            </div>
          </TransitionGroup>
        </Section>
      </template>
      <div v-if="!store.loading && !visible.length" class="panel grid flex-1 place-items-center px-8 py-10 text-center">
        <div>
          <FolderPlus class="mx-auto mb-3 size-7 text-fg-faint" />
          <p class="text-title">{{ search ? $t('projects.empty.filteredTitle') : $t('projects.empty.title') }}</p>
          <p v-if="!search" class="text-sub mt-1 leading-relaxed">{{ $t('projects.empty.description') }}</p>
        </div>
      </div>
    </div>
    </ContextMenu>
    <div class="flex shrink-0 gap-2">
      <button class="pill pill-plain h-8 flex-1 rounded-[10px]" @click="add"><FolderPlus class="size-[15px] opacity-80" />{{ $t('projects.add') }}</button>
      <button class="pill pill-plain h-8 flex-1 rounded-[10px]" :disabled="!!scan.scanId" @click="scan.start()"><Radar class="size-[15px] opacity-80" />{{ $t('projects.scan.start') }}</button>
    </div>
    <Transition name="view">
      <div v-if="dragging" class="pointer-events-none absolute inset-0 grid place-items-center rounded-[14px] border-2 border-dashed border-accent/70 bg-accent-soft font-medium text-accent backdrop-blur-sm">
        {{ $t('projects.dropHint') }}
      </div>
    </Transition>
    <EditProjectDialog v-model:open="editOpen" :project="editing" />
    <ConfirmDialog
      v-model:open="removeOpen"
      danger
      :title="$t('projects.remove.title', { name: removing?.name })"
      :description="$t('projects.remove.description')"
      :confirm-label="$t('projects.remove.confirm')"
      @confirm="removing && store.remove(removing.id)"
    />
  </div>
</template>
