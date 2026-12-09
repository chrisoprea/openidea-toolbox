import { describe, expect, it } from 'vitest'
import { useUpdateStore } from './store'

describe('useUpdateStore', () => {
  it('checks and installs an available update', async () => {
    const store = useUpdateStore()
    await store.check()
    const target = store.available.find((u) => u.canInstall)!
    expect(target).toBeDefined()
    await store.install(target.installationId)
    const after = store.statuses.find((u) => u.installationId === target.installationId)!
    expect(after.status).toBe('up_to_date')
    expect(store.installing).toBeNull()
  }, 10_000)

  it('reports and installs a Toolbox update', async () => {
    const store = useUpdateStore()
    await store.checkToolbox()
    expect(store.toolbox?.availableVersion).toBe('0.2.0')
    expect(store.toolbox?.canInstall).toBe(true)
    await store.installToolbox()
    expect(store.installingToolbox).toBe(false)
  })
})
