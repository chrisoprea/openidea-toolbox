import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { toast } from 'vue-sonner'
import { Events } from '@/lib/events'
import { unwrap } from '@/lib/notify'
import type { DownloadProgress, ToolboxUpdateDto, UpdateStatusDto } from '@/types/dto'
import { updatesApi } from './api'

export const useUpdateStore = defineStore('updates', () => {
  const statuses = ref<UpdateStatusDto[]>([])
  const toolbox = ref<ToolboxUpdateDto | null>(null)
  const checking = ref(false)
  const installing = ref<string | null>(null)
  const installingToolbox = ref(false)
  const download = ref<DownloadProgress | null>(null)
  const available = computed(() => statuses.value.filter((s) => s.status === 'available'))
  let listening = false

  async function listenProgress() {
    if (listening) return
    listening = true
    await listen<DownloadProgress>(Events.updateDownloadProgress, (e) => (download.value = e.payload))
  }

  async function load() {
    statuses.value = unwrap(await updatesApi.status()) ?? []
  }

  async function check() {
    checking.value = true
    const [products, tb] = await Promise.all([updatesApi.check(), updatesApi.toolboxCheck()])
    checking.value = false
    const res = unwrap(products)
    if (res) {
      statuses.value = res
      const n = available.value.length
      toast.success(n ? `${n} update(s) available` : 'Everything is up to date')
    }
    if (tb.success) toolbox.value = tb.data
  }

  async function checkToolbox() {
    const res = await updatesApi.toolboxCheck()
    if (res.success) toolbox.value = res.data
  }

  /** Installs only after explicit user confirmation in the UI; never silently. */
  async function install(installationId: string) {
    await listenProgress()
    installing.value = installationId
    download.value = null
    const res = unwrap(await updatesApi.install(installationId), 'Update installed')
    installing.value = null
    download.value = null
    if (res) {
      const i = statuses.value.findIndex((s) => s.installationId === installationId)
      if (i >= 0) statuses.value[i] = res
    }
  }

  /** "Get": install a product. Progress events are keyed by the product key. */
  async function get(productKey: string) {
    await listenProgress()
    installing.value = productKey
    download.value = null
    const res = unwrap(await updatesApi.get(productKey), 'Installed')
    installing.value = null
    download.value = null
    return res
  }

  /** Downloads, verifies and installs the Toolbox update, then the app restarts. */
  async function installToolbox() {
    installingToolbox.value = true
    unwrap(await updatesApi.toolboxInstall())
    installingToolbox.value = false
  }

  return {
    statuses, toolbox, checking, installing, installingToolbox, download, available,
    load, check, checkToolbox, install, get, installToolbox,
  }
})
