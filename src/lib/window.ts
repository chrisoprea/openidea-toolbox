import { getCurrentWindow } from '@tauri-apps/api/window'

/** Hides the tray popup (Escape). No-op outside Tauri. */
export async function hidePopup() {
  try {
    await getCurrentWindow().hide()
  } catch {
    // browser preview
  }
}
