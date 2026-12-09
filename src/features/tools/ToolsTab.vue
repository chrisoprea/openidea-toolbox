<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowUpRight, GripVertical, MoreVertical } from 'lucide-vue-next'
import ConfirmDialog from '@/components/ui/ConfirmDialog.vue'
import Menu from '@/components/ui/Menu.vue'
import ContextMenu from '@/components/ui/ContextMenu.vue'
import { separator, type MenuEntry } from '@/components/ui/menu'
import ProductIcon from '@/components/popup/ProductIcon.vue'
import Section from '@/components/popup/Section.vue'
import { pickExecutable } from '@/lib/dialogs'
import { isMod, isWindows, platform, shortcut } from '@/lib/platform'
import { unwrap } from '@/lib/notify'
import { productsApi } from '@/features/products/api'
import { useProductStore } from '@/features/products/store'
import { useUpdateStore } from '@/features/updates/store'
import type { InstallationDto, ProductDto } from '@/types/dto'

const props = defineProps<{ search: string }>()
const { t } = useI18n()
const products = useProductStore()
const updates = useUpdateStore()
const removing = ref<InstallationDto | null>(null)
const removeOpen = ref(false)
const confirmUpdate = ref<InstallationDto | null>(null)
const updateOpen = ref(false)
const uninstalling = ref<InstallationDto | null>(null)
const uninstallOpen = ref(false)

const match = (s: string) => !props.search || s.toLowerCase().includes(props.search.toLowerCase())
const installed = computed(() => products.installations.filter((i) => match(i.displayName)))
const available = computed(() => products.products.filter((p) => p.installationCount === 0 && match(p.displayName)))
const updateFor = (i: InstallationDto) => updates.statuses.find((u) => u.installationId === i.id && u.status === 'available')

function menu(i: InstallationDto): MenuEntry[] {
  const product = products.byKey.get(i.productKey)
  const entries: MenuEntry[] = [
    { label: t('tools.launch'), action: () => products.launch(i.id) },
  ]
  // Elevation (UAC) exists only on Windows.
  if (isWindows) entries.push({ label: t('installations.runAsAdmin'), action: () => products.runAsAdmin(i.id) })
  if (product?.downloadUrl) entries.push({ label: t('installations.whatsNew'), action: () => openPage(product) })
  entries.push({ label: t('installations.reveal', { app: t(`fileManager.${platform}`) }), action: () => products.reveal(i.id) })
  if (products.installationsOf(i.productKey).length > 1) {
    entries.push({ label: t('installations.setDefault'), disabled: i.isDefault, action: () => products.setDefault(i.id) })
  }
  entries.push(
    separator,
    { label: t('installations.remove'), action: () => ((removing.value = i), (removeOpen.value = true)) },
    { label: t('installations.uninstall'), danger: true, action: () => ((uninstalling.value = i), (uninstallOpen.value = true)) },
  )
  return entries
}


function availableMenu(p: ProductDto): MenuEntry[] {
  const entries: MenuEntry[] = []
  if (p.downloadUrl) {
    entries.push(
      { label: t('tools.get'), disabled: !!updates.installing, action: () => getProduct(p) },
      { label: t('tools.releasePage'), action: () => openPage(p) },
    )
  }
  entries.push({ label: t('tools.locate'), action: () => locate(p) })
  return entries
}

/** Reordering applies to the full list, so it is off while a search filters it. */
const canReorder = computed(() => !props.search && installed.value.length > 1)
const dragging = ref<string | null>(null)

/** Pointer-based drag (HTML5 drag events are taken by the window's file drop on Windows). */
function startDrag(e: PointerEvent, i: InstallationDto) {
  if (e.button !== 0) return
  e.preventDefault()
  const handle = e.currentTarget as HTMLElement
  handle.setPointerCapture(e.pointerId)
  dragging.value = i.id
  let moved = false
  const onMove = (ev: PointerEvent) => {
    const rows = [...document.querySelectorAll<HTMLElement>('[data-installation]')]
    // Target = number of other rows whose middle is above the pointer.
    const index = rows.filter((r) => {
      if (r.dataset.installation === i.id) return false
      const b = r.getBoundingClientRect()
      return ev.clientY > b.top + b.height / 2
    }).length
    moved = products.move(i.id, index) || moved
  }
  const onUp = () => {
    handle.removeEventListener('pointermove', onMove)
    handle.removeEventListener('pointerup', onUp)
    handle.removeEventListener('pointercancel', onUp)
    dragging.value = null
    if (moved) products.saveOrder()
  }
  handle.addEventListener('pointermove', onMove)
  handle.addEventListener('pointerup', onUp)
  handle.addEventListener('pointercancel', onUp)
}

/** Ctrl+Shift+Up/Down (⌘⇧ on macOS): move the focused row and keep focus on it. */
async function nudge(i: InstallationDto, delta: number) {
  if (!canReorder.value) return
  const index = products.installations.findIndex((x) => x.id === i.id)
  if (!products.move(i.id, index + delta)) return
  await nextTick()
  document.querySelector<HTMLElement>(`[data-installation="${i.id}"] .row`)?.focus()
  products.saveOrder()
}

/** Opens the official release page in the browser (URL resolved by the backend). */
async function openPage(p: ProductDto) {
  unwrap(await productsApi.openDownload(p.productKey))
}

/** Downloads, verifies and installs the product, then shows it under Installed. */
async function getProduct(p: ProductDto) {
  if (updates.installing) return
  if (await updates.get(p.productKey)) await products.load()
}

/** Progress label for the product being installed. */
function progressLabel(key: string): string {
  const d = updates.download
  if (!d || d.installationId !== key) return t('tools.preparing')
  if (!d.total) return t('tools.downloading')
  const pct = Math.min(100, Math.round((d.downloaded / d.total) * 100))
  return pct >= 100 ? t('tools.installing') : `${pct}%`
}

async function locate(p: ProductDto) {
  const path = await pickExecutable(t('installations.pickExe'))
  if (path) await products.register(p.productKey, path)
}

onMounted(() => {
  if (!products.products.length) products.load()
})
</script>

<template>
  <div class="scroll-area -mr-2 flex h-full flex-col gap-2.5 pr-0.5">
    <Section :title="$t('tools.installed')">
      <p v-if="!installed.length" class="px-2.5 pt-1 pb-3 leading-relaxed text-fg-muted">{{ $t('tools.noneInstalled') }}</p>
      <TransitionGroup name="list" tag="div">
        <div v-for="i in installed" :key="i.id" :data-installation="i.id" :class="dragging === i.id && 'relative z-10'">
        <ContextMenu :items="menu(i)">
        <div
          class="row group relative flex cursor-default items-center gap-3.5 px-2.5 py-2.5"
          :class="{ 'bg-fill-strong': products.launching === i.id || dragging === i.id, 'shadow-lg': dragging === i.id }"
          :aria-busy="products.launching === i.id"
          tabindex="0"
          @click="products.launch(i.id)"
          @keydown.enter="products.launch(i.id)"
          @keydown.shift.up="isMod($event) && ($event.preventDefault(), nudge(i, -1))"
          @keydown.shift.down="isMod($event) && ($event.preventDefault(), nudge(i, 1))"
        >
          <button
            v-if="canReorder"
            class="absolute top-1/2 left-0 -translate-y-1/2 cursor-grab touch-none rounded p-0.5 text-fg-faint opacity-0 group-hover:opacity-100 hover:text-fg active:cursor-grabbing"
            :class="dragging === i.id && 'opacity-100'"
            :title="`${$t('tools.reorder')}  ${shortcut('Mod+Shift+Up/Down')}`"
            :aria-label="$t('tools.reorder')"
            tabindex="-1"
            @click.stop
            @pointerdown="startDrag($event, i)"
          >
            <GripVertical class="size-3.5" />
          </button>
          <ProductIcon :product-key="i.productKey" :size="40" />
          <div class="min-w-0 flex-1">
            <div class="text-title truncate">{{ i.displayName }}</div>
            <div v-if="products.launching === i.id" class="text-sub mt-[3px] truncate text-accent">{{ $t('tools.starting') }}</div>
            <div v-else class="text-sub mt-[3px] truncate">{{ i.version ?? $t('installations.unknownVersion') }}</div>
          </div>
          <Menu :items="menu(i)">
            <button class="icon-btn opacity-0 group-hover:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100" :aria-label="$t('projects.actionsLabel')" @click.stop>
              <MoreVertical class="size-4" />
            </button>
          </Menu>
          <button
            v-if="updateFor(i)"
            class="btn btn-solid -ml-2"
            :disabled="!!updates.installing"
            @click.stop="updateFor(i)!.canInstall ? ((confirmUpdate = i), (updateOpen = true)) : undefined"
          >
            {{ updates.installing === i.id ? $t('updates.installing') : $t('tools.updateTo', { v: updateFor(i)!.availableVersion }) }}
          </button>
        </div>
        </ContextMenu>
        </div>
      </TransitionGroup>
    </Section>

    <Section v-if="available.length" :title="$t('tools.available')" collapsible>
      <ContextMenu v-for="p in available" :key="p.productKey" :items="availableMenu(p)">
      <div class="row group flex gap-3.5 px-2.5 py-2.5">
        <ProductIcon :product-key="p.productKey" :size="40" />
        <div class="min-w-0 flex-1">
          <div class="flex items-center">
            <span class="text-title">{{ p.displayName }}</span>
            <button
              v-if="p.downloadUrl"
              class="ml-auto rounded-md p-0.5 text-fg-faint opacity-0 transition-opacity group-hover:opacity-100 hover:text-fg focus-visible:opacity-100"
              :title="$t('tools.releasePage')"
              :aria-label="$t('tools.releasePage')"
              @click="openPage(p)"
            >
              <ArrowUpRight class="size-4" />
            </button>
          </div>
          <div class="text-sub mt-[3px] leading-snug">{{ p.description }}</div>
          <div class="mt-2.5 flex gap-1.5">
            <button
              v-if="p.downloadUrl"
              class="btn btn-outline min-w-[64px] tabular-nums"
              :disabled="!!updates.installing"
              :aria-busy="updates.installing === p.productKey"
              @click="getProduct(p)"
            >
              {{ updates.installing === p.productKey ? progressLabel(p.productKey) : $t('tools.get') }}
            </button>
            <button class="btn text-fg-muted hover:bg-fill hover:text-fg" @click="locate(p)">{{ $t('tools.locate') }}</button>
          </div>
        </div>
      </div>
      </ContextMenu>
    </Section>

    <ConfirmDialog
      v-model:open="removeOpen"
      danger
      :title="$t('installations.removeTitle', { name: removing?.displayName })"
      :description="$t('installations.removeDescription')"
      @confirm="removing && products.remove(removing.id)"
    />
    <ConfirmDialog
      v-model:open="uninstallOpen"
      danger
      :title="$t('installations.uninstallTitle', { name: uninstalling?.displayName })"
      :description="$t('installations.uninstallDescription', { name: uninstalling?.displayName })"
      :confirm-label="$t('installations.uninstall').replace('…', '')"
      @confirm="uninstalling && products.uninstall(uninstalling.id)"
    />
    <ConfirmDialog
      v-model:open="updateOpen"
      :title="$t('updates.confirmTitle', { name: confirmUpdate?.displayName, v: confirmUpdate && updateFor(confirmUpdate)?.availableVersion })"
      :description="$t('updates.confirmDescription')"
      :confirm-label="$t('updates.install')"
      @confirm="confirmUpdate && updates.install(confirmUpdate.id)"
    />
  </div>
</template>
