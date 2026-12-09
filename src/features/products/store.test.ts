import { describe, expect, it } from 'vitest'
import type { ProjectDto } from '@/types/dto'
import { useProductStore } from './store'

const project = (technologies: string[]) => ({ technologies }) as ProjectDto

describe('useProductStore', () => {
  it('reports capabilities per product', async () => {
    const store = useProductStore()
    await store.load()
    expect(store.supports('openidea', 'update_install')).toBe(true)
    expect(store.supports('datacraft', 'project_association')).toBe(false)
  })

  it('offers products by project technology', async () => {
    const store = useProductStore()
    await store.load()
    const keys = (techs: string[]) => store.launchTargets(project(techs)).map((t) => t.product.productKey)
    // OpenIDEA accepts every project; CrabCraft only Rust; DataCraft never (not project-based).
    expect(keys(['Rust'])).toEqual(['openidea', 'crabcraft'])
    expect(keys(['PHP'])).toEqual(['openidea'])
  })

  it('keeps a single default installation per product', async () => {
    const store = useProductStore()
    await store.load()
    const nightly = store.installationsOf('openidea').find((i) => !i.isDefault)!
    await store.setDefault(nightly.id)
    const defaults = store.installationsOf('openidea').filter((i) => i.isDefault)
    expect(defaults.map((i) => i.id)).toEqual([nightly.id])
  })
})
