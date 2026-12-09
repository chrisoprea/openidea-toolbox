import { describe, expect, it, afterEach } from 'vitest'
import { mockIPC, clearMocks } from '@tauri-apps/api/mocks'
import { call } from './ipc'

afterEach(() => clearMocks())

describe('call', () => {
  it('wraps successful responses', async () => {
    mockIPC((cmd) => (cmd === 'settings_get' ? { version: '0.1.0' } : null))
    const res = await call<{ version: string }>('settings_get')
    expect(res).toEqual({ success: true, data: { version: '0.1.0' }, error: null })
  })

  it('normalizes structured errors', async () => {
    mockIPC(() => {
      throw { code: 'NOT_FOUND', message: 'Missing' }
    })
    const res = await call('x')
    expect(res.success).toBe(false)
    expect(res.error).toEqual({ code: 'NOT_FOUND', message: 'Missing' })
  })
})
