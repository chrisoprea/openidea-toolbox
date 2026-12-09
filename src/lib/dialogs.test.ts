import { describe, expect, it, vi } from 'vitest'

const calls: Array<[string, unknown]> = []
vi.mock('@/lib/ipc', () => ({
  call: vi.fn(async (cmd: string, args: unknown) => {
    calls.push([cmd, args])
    return { success: true, data: null, error: null }
  }),
}))
const openDialog = vi.fn()
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: (o: unknown) => openDialog(o) }))

import { pickExecutable } from './dialogs'

describe('pickExecutable', () => {
  it('holds the popup open while the dialog is up', async () => {
    calls.length = 0
    openDialog.mockImplementationOnce(async () => {
      expect(calls).toEqual([['popup_dialog_open', { open: true }]])
      return 'C:/Apps/OpenIDEA/openidea.exe'
    })
    expect(await pickExecutable('Pick')).toBe('C:/Apps/OpenIDEA/openidea.exe')
    expect(calls.at(-1)).toEqual(['popup_dialog_open', { open: false }])
  })

  it('releases the popup when the dialog fails', async () => {
    calls.length = 0
    openDialog.mockRejectedValueOnce(new Error('denied'))
    await expect(pickExecutable('Pick')).rejects.toThrow('denied')
    expect(calls.at(-1)).toEqual(['popup_dialog_open', { open: false }])
  })
})
