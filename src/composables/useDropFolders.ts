import { onScopeDispose, ref } from 'vue'
import { getCurrentWebview } from '@tauri-apps/api/webview'

/**
 * Native drag & drop of folders onto the window. Tauri delivers real filesystem paths;
 * the backend validates that each one is a directory before registering it.
 */
export function useDropFolders(onDrop: (paths: string[]) => void) {
  const dragging = ref(false)
  let unlisten: (() => void) | null = null
  let disposed = false

  try {
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const p = event.payload
        if (p.type === 'enter' || p.type === 'over') dragging.value = true
        else if (p.type === 'leave') dragging.value = false
        else if (p.type === 'drop') {
          dragging.value = false
          if (p.paths.length) onDrop(p.paths)
        }
      })
      .then((fn) => (disposed ? fn() : (unlisten = fn)))
      .catch(() => {})
  } catch {
    // Not running inside Tauri (browser preview): drag & drop of paths is unavailable.
  }

  onScopeDispose(() => {
    disposed = true
    unlisten?.()
  })
  return { dragging }
}
