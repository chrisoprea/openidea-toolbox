<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { FolderPlus, Radar, X } from 'lucide-vue-next'
import LogoMark from '@/components/popup/LogoMark.vue'
import Button from '@/components/ui/Button.vue'
import Input from '@/components/ui/Input.vue'
import Select from '@/components/ui/Select.vue'
import Switch from '@/components/ui/Switch.vue'
import { useTheme } from '@/composables/useTheme'
import { pickFolder } from '@/lib/dialogs'
import { iconGroups } from '@/lib/icons'
import { platform } from '@/lib/platform'
import { cloneJson } from '@/lib/utils'
import { unwrap } from '@/lib/notify'
import { scanRootsApi } from '@/features/projects/api'
import { useProductStore } from '@/features/products/store'
import type { ScanRootDto, SettingsDto, StorageInfo } from '@/types/dto'
import { settingsApi } from './api'
import { useSettingsStore } from './store'

const store = useSettingsStore()
const products = useProductStore()
const { theme } = useTheme()
const draft = ref<SettingsDto | null>(null)
const roots = ref<ScanRootDto[]>([])
const storage = ref<StorageInfo | null>(null)
const newExclusion = ref('')
const { t } = useI18n()

const themes = computed(() => (['system', 'light', 'dark'] as const).map((value) => ({ value, label: t(`settings.themes.${value}`) })))
const channels = [
  { value: 'stable' as const, label: 'Stable' },
  { value: 'nightly' as const, label: 'Nightly' },
]
const projectProducts = computed(() =>
  products.products
    .filter((p) => p.capabilities.includes('project_association'))
    .map((p) => ({ value: p.productKey, label: p.displayName })))

watch(() => store.settings, (s) => (draft.value = s ? cloneJson(s) : null), { immediate: true })
watch(() => draft.value?.general.theme, (t) => t && (theme.value = t))

async function addRoot() {
  const path = await pickFolder('Add scan root')
  if (!path) return
  const r = unwrap(await scanRootsApi.add(path))
  if (r) roots.value.push(r)
}

async function removeRoot(id: string) {
  if (unwrap(await scanRootsApi.remove(id)) === null) roots.value = roots.value.filter((r) => r.id !== id)
}

async function toggleRoot(r: ScanRootDto, enabled: boolean) {
  const res = unwrap(await scanRootsApi.setEnabled(r.id, enabled))
  if (res) r.enabled = res.enabled
}

function addExclusion() {
  const v = newExclusion.value.trim()
  if (v && draft.value && !draft.value.workspace.excludedDirectories.includes(v)) draft.value.workspace.excludedDirectories.push(v)
  newExclusion.value = ''
}

async function backup() {
  const dir = await pickFolder('Choose backup folder')
  if (dir) unwrap(await settingsApi.backup(dir), 'Backup created')
}

onMounted(async () => {
  store.load()
  if (!products.products.length) products.load()
  roots.value = unwrap(await scanRootsApi.list()) ?? []
  storage.value = unwrap(await settingsApi.storage())
})
</script>

<template>
  <form v-if="draft" class="flex h-full flex-col" @submit.prevent="store.save(draft)">
    <div class="scroll-area -mr-2 min-h-0 flex-1 pr-0.5 pb-2">
      <h3 class="group-label">{{ $t('settings.tools') }}</h3>
      <div class="panel group-list">
        <div class="set-row">
          <Radar class="size-4 text-accent" />
          <span class="flex-1 text-fg-muted">{{ $t('settings.detectHint') }}</span>
          <button type="button" class="pill pill-accent" :disabled="products.detecting" @click="products.detect()">
            {{ products.detecting ? $t('products.detecting') : $t('products.detect') }}
          </button>
        </div>
      </div>

      <h3 class="group-label">{{ $t('settings.general') }}</h3>
      <div class="panel group-list">
        <div class="set-row"><span class="flex-1">{{ $t('settings.theme') }}</span>
          <Select v-model="draft.general.theme" :label="$t('settings.theme')" :options="themes" />
        </div>
        <div class="set-row"><span class="flex-1">{{ $t('settings.language') }}</span>
          <Select v-model="draft.general.language" :label="$t('settings.language')" :options="[{ value: 'en', label: 'English' }]" />
        </div>
        <div class="set-row"><span class="flex-1">{{ $t(`settings.launchAtStartup.${platform}`) }}</span><Switch v-model="draft.general.launchAtStartup" /></div>
        <div class="set-row"><span class="flex-1">{{ $t('settings.minimizeToTray') }}</span><Switch v-model="draft.general.minimizeToTray" /></div>
        <div class="set-row"><span class="flex-1">{{ $t('settings.notifications') }}</span><Switch v-model="draft.general.notifications" /></div>
      </div>

      <h3 class="group-label">{{ $t('settings.icon') }}</h3>
      <div class="panel group-list" role="radiogroup" :aria-label="$t('settings.icon')">
        <div v-for="(keys, group) in iconGroups" :key="group" class="px-3 pt-2.5 pb-3">
          <div class="mb-1.5 px-1 text-[12px] text-fg-muted">{{ $t(`settings.iconGroups.${group}`) }}</div>
          <div class="grid grid-cols-7 gap-1.5">
            <label v-for="i in keys" :key="i" class="icon-choice" :title="$t(`settings.icons.${i}`)">
              <input v-model="draft.general.icon" type="radio" name="icon" :value="i" class="sr-only" :aria-label="$t(`settings.icons.${i}`)" />
              <LogoMark :icon="i" class="size-8" />
            </label>
          </div>
        </div>
      </div>
      <p class="group-foot">{{ $t('settings.iconHint') }}</p>

      <h3 class="group-label">{{ $t('settings.scanRoots') }}</h3>
      <div class="panel group-list">
        <div v-for="r in roots" :key="r.id" class="set-row">
          <Switch :model-value="r.enabled" @update:model-value="(v: boolean) => toggleRoot(r, v)" />
          <span class="flex-1 truncate" :class="!r.enabled && 'text-fg-muted'">{{ r.path }}</span>
          <button type="button" class="icon-btn -mr-1.5" :aria-label="$t('common.delete')" @click="removeRoot(r.id)"><X class="size-4" /></button>
        </div>
        <div v-if="!roots.length" class="set-row text-fg-muted">{{ $t('settings.noRoots') }}</div>
        <button type="button" class="set-row w-full text-accent hover:bg-fill" @click="addRoot">
          <FolderPlus class="size-4" />{{ $t('common.add') }}
        </button>
      </div>

      <h3 class="group-label">{{ $t('settings.exclusions') }}</h3>
      <div class="panel p-3">
        <div class="mb-2.5 flex flex-wrap gap-1.5">
          <button
            v-for="(e, i) in draft.workspace.excludedDirectories"
            :key="e"
            type="button"
            class="group/chip flex items-center gap-1 rounded-full bg-fill py-1 pr-1.5 pl-2.5 text-[12px] transition-colors hover:bg-fill-strong"
            :title="$t('common.delete')"
            @click="draft.workspace.excludedDirectories.splice(i, 1)"
          >{{ e }}<X class="size-3 text-fg-faint group-hover/chip:text-fg" /></button>
        </div>
        <Input v-model="newExclusion" :placeholder="$t('settings.exclusionPlaceholder')" @keydown.enter.prevent="addExclusion" />
      </div>
      <div class="panel group-list mt-2.5">
        <div class="set-row"><span class="flex-1">{{ $t('settings.nestedProjects') }}</span><Switch v-model="draft.workspace.nestedProjects" /></div>
        <div class="set-row"><span class="flex-1">{{ $t('settings.autoScan') }}</span><Switch v-model="draft.workspace.autoScan" /></div>
        <label class="set-row" :class="!draft.workspace.autoScan && 'opacity-45'"><span class="flex-1">{{ $t('settings.scanInterval') }}</span>
          <input v-model.number="draft.workspace.scanIntervalHours" type="number" min="1" class="field w-16 text-right" :disabled="!draft.workspace.autoScan" />
        </label>
      </div>

      <h3 class="group-label">{{ $t('settings.ide') }}</h3>
      <div class="panel group-list">
        <div class="set-row"><span class="flex-1">{{ $t('settings.defaultProduct') }}</span>
          <Select v-model="draft.ide.defaultProductKey" :label="$t('settings.defaultProduct')" :options="projectProducts" />
        </div>
      </div>
      <p class="group-foot">{{ $t('settings.ideHint') }}</p>

      <h3 class="group-label">{{ $t('settings.updates') }}</h3>
      <div class="panel group-list">
        <div class="set-row"><span class="flex-1">{{ $t('settings.autoCheck') }}</span><Switch v-model="draft.updates.autoCheck" /></div>
        <label class="set-row" :class="!draft.updates.autoCheck && 'opacity-45'"><span class="flex-1">{{ $t('settings.checkInterval') }}</span>
          <input v-model.number="draft.updates.checkIntervalHours" type="number" min="1" class="field w-16 text-right" :disabled="!draft.updates.autoCheck" />
        </label>
        <div class="set-row"><span class="flex-1">{{ $t('settings.channel') }}</span>
          <Select v-model="draft.updates.channel" :label="$t('settings.channel')" :options="channels" />
        </div>
        <div class="set-row"><span class="flex-1">{{ $t('settings.notifyUpdates') }}</span><Switch v-model="draft.updates.notify" /></div>
      </div>

      <h3 class="group-label">{{ $t('settings.storage') }}</h3>
      <div class="panel group-list">
        <template v-if="storage">
          <div class="set-row"><span class="w-24 shrink-0 text-fg-muted">{{ $t('settings.dataDir') }}</span><span class="truncate text-[12px] select-text">{{ storage.dataDir }}</span></div>
          <div class="set-row"><span class="w-24 shrink-0 text-fg-muted">{{ $t('settings.database') }}</span><span class="truncate text-[12px] select-text">{{ storage.databasePath }}</span></div>
          <div class="set-row"><span class="w-24 shrink-0 text-fg-muted">{{ $t('settings.logs') }}</span><span class="truncate text-[12px] select-text">{{ storage.logsDir }}</span></div>
        </template>
        <button type="button" class="set-row w-full text-accent hover:bg-fill" @click="backup">{{ $t('settings.backupNow') }}</button>
      </div>
    </div>
    <div class="shrink-0 pt-2.5">
      <Button type="submit" variant="primary" class="h-9 w-full rounded-[10px]" :disabled="store.saving">{{ $t('common.save') }}</Button>
    </div>
  </form>
</template>

<style scoped>
@reference '../../assets/main.css';
.group-label { @apply px-4 pt-4 pb-1.5 text-[11.5px] font-medium tracking-[0.02em] text-fg-muted uppercase; }
.group-label:first-child { @apply pt-1; }
.group-foot { @apply px-4 pt-1.5 text-[11.5px] leading-snug text-fg-faint; }
.group-list > * + * { box-shadow: inset 0 0.5px 0 var(--color-separator); }
.set-row { @apply flex min-h-11 items-center gap-3 px-4 py-1.5 text-[13px] transition-colors first:rounded-t-[14px] last:rounded-b-[14px]; }
.icon-choice { @apply relative grid aspect-square cursor-pointer place-items-center rounded-[10px] transition-colors hover:bg-fill; }
.icon-choice:has(:checked) { @apply bg-accent-soft ring-2 ring-accent; }
.icon-choice:has(:focus-visible) { outline: 2px solid var(--color-accent); outline-offset: 3px; }
.field { @apply h-7 rounded-[7px] bg-fill px-2 text-[12.5px] outline-none ring-accent/60 focus:ring-2; }
.field option { background: var(--color-elevated); }
</style>
