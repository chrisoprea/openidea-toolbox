import { open as openDialog, type OpenDialogOptions } from '@tauri-apps/plugin-dialog'
import { call } from '@/lib/ipc'
import { platform } from '@/lib/platform'

/** Keeps the popup up while the dialog has the focus: hiding it would hide the dialog too. */
async function open(options: OpenDialogOptions) {
  await call<null>('popup_dialog_open', { open: true })
  try {
    return await openDialog(options)
  } finally {
    await call<null>('popup_dialog_open', { open: false })
  }
}

/** Native folder picker; returns an absolute path or null when cancelled. */
export async function pickFolder(title: string): Promise<string | null> {
  const result = await open({ directory: true, multiple: false, title })
  return typeof result === 'string' ? result : null
}

/** Native executable picker: `.exe` on Windows, `.app` bundles on macOS, any file on Linux. */
export async function pickExecutable(title: string): Promise<string | null> {
  const extensions = platform === 'windows' ? ['exe'] : platform === 'macos' ? ['app'] : null
  const filters = extensions ? [{ name: 'Application', extensions }] : undefined
  const result = await open({ directory: false, multiple: false, title, filters })
  return typeof result === 'string' ? result : null
}
