import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { onScopeDispose } from 'vue'

/** Event names emitted by the Rust backend. */
export const Events = {
  scanProgress: 'project-scan-progress',
  scanCompleted: 'project-scan-completed',
  scanFailed: 'project-scan-failed',
  detectionCompleted: 'product-detection-completed',
  updateCheckCompleted: 'update-check-completed',
  updateDownloadProgress: 'update-download-progress',
  processStarted: 'process-started',
  projectsChanged: 'projects-changed',
  installationsChanged: 'installations-changed',
  popupHidden: 'popup-hidden',
} as const

/** Subscribes to a backend event and unsubscribes when the calling scope is disposed. */
export function useTauriEvent<T>(name: string, handler: (payload: T) => void) {
  let unlisten: UnlistenFn | null = null
  let disposed = false
  listen<T>(name, (e) => handler(e.payload)).then((fn) => {
    if (disposed) fn()
    else unlisten = fn
  })
  onScopeDispose(() => {
    disposed = true
    unlisten?.()
  })
}
