import { defineStore } from 'pinia'
import { computed, reactive, ref, watch } from 'vue'
import { watchDebounced } from '@vueuse/core'
import { unwrap } from '@/lib/notify'
import type { AppError } from '@/lib/ipc'
import type { GroupDto, ProjectDto, ProjectQuery, ProjectSort, ProjectUpdate } from '@/types/dto'
import { groupsApi, projectsApi, tagsApi } from './api'

export type ViewMode = 'list' | 'grid'

/**
 * Projects view state. The backend is the source of truth: the store holds only the
 * current page of results plus filter state, and re-queries when filters change.
 */
export const useProjectStore = defineStore('projects', () => {
  const items = ref<ProjectDto[]>([])
  const total = ref(0)
  const nextCursor = ref<string | null>(null)
  const loading = ref(false)
  const error = ref<AppError | null>(null)
  const technologies = ref<string[]>([])
  const groups = ref<GroupDto[]>([])
  const tags = ref<string[]>([])
  const viewMode = ref<ViewMode>('list')

  const filters = reactive({
    search: '',
    technology: null as string | null,
    groupId: null as string | null,
    tag: null as string | null,
    favoritesOnly: false,
    sort: 'name' as ProjectSort,
  })

  const query = computed<ProjectQuery>(() => ({ ...filters, limit: 200 }))
  const hasFilters = computed(() =>
    Boolean(filters.search || filters.technology || filters.groupId || filters.tag || filters.favoritesOnly))

  let requestSeq = 0
  async function load() {
    const seq = ++requestSeq
    loading.value = true
    const res = await projectsApi.list(query.value)
    if (seq !== requestSeq) return // a newer query superseded this one
    loading.value = false
    error.value = res.error
    if (res.success) {
      items.value = res.data.items
      total.value = res.data.total
      nextCursor.value = res.data.nextCursor
    }
  }

  async function loadMore() {
    if (!nextCursor.value || loading.value) return
    loading.value = true
    const res = await projectsApi.list({ ...query.value, cursor: nextCursor.value })
    loading.value = false
    const page = unwrap(res)
    if (page) {
      items.value.push(...page.items)
      nextCursor.value = page.nextCursor
    }
  }

  async function loadFacets() {
    const [t, g, tg] = await Promise.all([projectsApi.technologies(), groupsApi.list(), tagsApi.list()])
    technologies.value = t.data ?? []
    groups.value = g.data ?? []
    tags.value = tg.data ?? []
  }

  function replace(updated: ProjectDto) {
    const i = items.value.findIndex((p) => p.id === updated.id)
    if (i >= 0) items.value[i] = updated
  }

  async function register(path: string) {
    const p = unwrap(await projectsApi.register(path), 'Project added')
    if (p) await Promise.all([load(), loadFacets()])
    return p
  }

  async function update(request: ProjectUpdate) {
    const p = unwrap(await projectsApi.update(request), 'Project updated')
    if (p) {
      replace(p)
      await loadFacets()
    }
    return p
  }

  async function remove(id: string) {
    if (unwrap(await projectsApi.remove(id), 'Removed from Toolbox') === null) {
      items.value = items.value.filter((p) => p.id !== id)
      total.value = Math.max(0, total.value - 1)
    }
  }

  async function toggleFavorite(p: ProjectDto) {
    const updated = unwrap(await projectsApi.setFavorite(p.id, !p.isFavorite))
    if (updated) filters.favoritesOnly ? load() : replace(updated)
  }

  async function togglePinned(p: ProjectDto) {
    if (unwrap(await projectsApi.setPinned(p.id, !p.isPinned))) await load()
  }

  async function open(p: ProjectDto, installationId?: string) {
    const res = await projectsApi.open(p.id, installationId)
    if (unwrap(res)) {
      replace({ ...p, lastOpenedAt: new Date().toISOString() })
    }
    return res.success
  }

  async function createGroup(name: string) {
    const g = unwrap(await groupsApi.create(name))
    if (g) groups.value.push(g)
    return g
  }

  async function deleteGroup(id: string) {
    if (unwrap(await groupsApi.remove(id)) === null) {
      groups.value = groups.value.filter((g) => g.id !== id)
      if (filters.groupId === id) filters.groupId = null
    }
  }

  function resetFilters() {
    Object.assign(filters, { search: '', technology: null, groupId: null, tag: null, favoritesOnly: false })
  }

  watchDebounced(() => filters.search, load, { debounce: 150 })
  watch(() => [filters.technology, filters.groupId, filters.tag, filters.favoritesOnly, filters.sort], load)

  return {
    items, total, nextCursor, loading, error, technologies, groups, tags, viewMode, filters, hasFilters,
    load, loadMore, loadFacets, register, update, remove, toggleFavorite, togglePinned, open,
    createGroup, deleteGroup, resetFilters,
  }
})
