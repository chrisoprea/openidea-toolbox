import { readText } from '@tauri-apps/plugin-clipboard-manager'

/** Clipboard text through Tauri (no WebView permission prompt), the browser API in mock mode. */
export async function readClipboardText(): Promise<string> {
  try {
    return (await readText()) ?? ''
  } catch {
    try {
      return await navigator.clipboard.readText()
    } catch {
      return ''
    }
  }
}
