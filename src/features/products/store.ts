import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { toast } from 'vue-sonner'
import { unwrap } from '@/lib/notify'
import type { CapabilityKey, InstallationDto, ProductDto, ProjectDto } from '@/types/dto'
import { installationsApi, productsApi } from './api'

/** Products and their installations. Shared by projects and updates. */
export const useProductStore = defineStore('products', () => {
  const products = ref<ProductDto[]>([])
  const installations = ref<InstallationDto[]>([])
  const loading = ref(false)
  const detecting = ref(false)

  const byKey = computed(() => new Map(products.value.map((p) => [p.productKey, p])))

  function supports(productKey: string, capability: CapabilityKey) {
    return byKey.value.get(productKey)?.capabilities.includes(capability) ?? false
  }

  function installationsOf(productKey: string) {
    return installations.value.filter((i) => i.productKey === productKey)
  }

  /** Installations that can open the given project, grouped by product (capability + technology match). */
  function launchTargets(project: ProjectDto) {
    return products.value
      .filter((p) => p.capabilities.includes('launch') && p.capabilities.includes('project_association'))
      // Remote projects open only in products that do Remote Development.
      .filter((p) => !project.remote || p.capabilities.includes('remote_projects'))
      .filter((p) => project.remote || !p.projectTechnologies.length || p.projectTechnologies.some((t) => project.technologies.includes(t)))
      .map((product) => ({ product, installations: installationsOf(product.productKey) }))
      .filter((t) => t.installations.length > 0)
  }

  async function load() {
    loading.value = true
    const [p, i] = await Promise.all([productsApi.list(), installationsApi.list()])
    loading.value = false
    products.value = unwrap(p) ?? []
    installations.value = unwrap(i) ?? []
  }

  async function detect() {
    detecting.value = true
    const reports = unwrap(await productsApi.detect())
    detecting.value = false
    if (reports) {
      const failed = reports.filter((r) => r.error)
      const found = reports.reduce((n, r) => n + r.found, 0)
      failed.length
        ? toast.warning(`Detection finished with ${failed.length} error(s)`, { description: failed.map((f) => `${f.productKey}: ${f.error}`).join('\n') })
        : toast.success(`Detection finished: ${found} installation(s)`)
      await load()
    }
  }

  async function register(productKey: string, path: string) {
    if (unwrap(await installationsApi.register(productKey, path), 'Installation registered')) await load()
  }

  async function rename(id: string, name: string) {
    if (unwrap(await installationsApi.rename(id, name))) await load()
  }

  async function setDefault(id: string) {
    if (unwrap(await installationsApi.setDefault(id))) await load()
  }

  async function setLaunchArgs(id: string, args: string[]) {
    if (unwrap(await installationsApi.setLaunchArgs(id, args), 'Launch arguments saved')) await load()
  }

  async function remove(id: string) {
    if (unwrap(await installationsApi.remove(id), 'Installation removed from Toolbox') === null) await load()
  }

  /** Moves an installation to `index` locally (live while dragging); `saveOrder` persists it. */
  function move(id: string, index: number) {
    const list = [...installations.value]
    const from = list.findIndex((i) => i.id === id)
    const to = Math.max(0, Math.min(index, list.length - 1))
    if (from < 0 || from === to) return false
    list.splice(to, 0, ...list.splice(from, 1))
    installations.value = list
    return true
  }

  async function saveOrder() {
    if (unwrap(await installationsApi.reorder(installations.value.map((i) => i.id))) !== null) return
    await load() // failed: show the stored order again
  }

  async function runAsAdmin(id: string) {
    unwrap(await installationsApi.runAsAdmin(id))
  }

  async function reveal(id: string) {
    unwrap(await installationsApi.reveal(id))
  }

  async function uninstall(id: string) {
    const outcome = unwrap(await installationsApi.uninstall(id))
    if (outcome === 'removed') {
      toast.success('Uninstalled')
      await load()
    } else if (outcome === 'started') {
      toast.info('Finish the uninstall in the window that opened')
    }
  }

  /** Installation currently being started; shown as a "Starting…" state on its row. */
  const launching = ref<string | null>(null)

  async function launch(installationId: string) {
    if (launching.value === installationId) return
    launching.value = installationId
    try {
      return unwrap(await installationsApi.launch(installationId))
    } finally {
      // Keep the state visible briefly: the IDE window takes a moment to appear.
      setTimeout(() => { if (launching.value === installationId) launching.value = null }, 1200)
    }
  }

  return {
    products, installations, loading, launching, detecting, byKey, supports, installationsOf, launchTargets,
    load, detect, register, rename, setDefault, setLaunchArgs, remove, launch, move, saveOrder, runAsAdmin, reveal, uninstall,
  }
})
