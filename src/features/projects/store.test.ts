import { describe, expect, it } from 'vitest'
import { nextTick } from 'vue'
import { useProjectStore } from './store'

const flush = () => new Promise((r) => setTimeout(r, 0))

describe('useProjectStore', () => {
  it('loads the catalog with pinned projects first', async () => {
    const store = useProjectStore()
    await store.load()
    expect(store.total).toBeGreaterThan(0)
    expect(store.items[0]!.isPinned).toBe(true)
  })

  it('filters by technology and favorites', async () => {
    const store = useProjectStore()
    store.filters.technology = 'Laravel'
    await nextTick()
    await flush()
    expect(store.items.map((p) => p.name)).toEqual(['billing-api'])

    store.filters.technology = null
    store.filters.favoritesOnly = true
    await nextTick()
    await flush()
    expect(store.items.every((p) => p.isFavorite)).toBe(true)
    expect(store.hasFilters).toBe(true)
  })

  it('registers a project and rejects duplicates', async () => {
    const store = useProjectStore()
    await store.load()
    const before = store.total
    expect(await store.register('D:\\Work\\fresh')).not.toBeNull()
    expect(store.total).toBe(before + 1)
    expect(await store.register('d:\\work\\FRESH')).toBeNull()
  })

  it('removes only the catalog entry', async () => {
    const store = useProjectStore()
    await store.load()
    const target = store.items[0]!
    await store.remove(target.id)
    expect(store.items.find((p) => p.id === target.id)).toBeUndefined()
  })

  it('updates metadata and normalizes tags', async () => {
    const store = useProjectStore()
    await store.load()
    const p = store.items[0]!
    const updated = await store.update({ id: p.id, name: ' Renamed ', tags: ['a', ' a ', '', 'b'] })
    expect(updated?.name).toBe('Renamed')
    expect(updated?.tags).toEqual(['a', 'b'])
  })

  it('records last opened on open', async () => {
    const store = useProjectStore()
    await store.load()
    const p = store.items.find((x) => !x.lastOpenedAt)!
    expect(await store.open(p)).toBe(true)
    expect(store.items.find((x) => x.id === p.id)!.lastOpenedAt).not.toBeNull()
  })
})
