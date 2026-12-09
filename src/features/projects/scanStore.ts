import { defineStore } from 'pinia'
import { ref } from 'vue'
import { toast } from 'vue-sonner'
import { listen } from '@tauri-apps/api/event'
import { Events } from '@/lib/events'
import { unwrap } from '@/lib/notify'
import type { ScanProgress, ScanResult } from '@/types/dto'
import { projectsApi } from './api'

/** Tracks the single active project scan; listens to backend scan events for the app lifetime. */
export const useScanStore = defineStore('scan', () => {
  const scanId = ref<string | null>(null)
  const progress = ref<ScanProgress | null>(null)
  const lastResult = ref<ScanResult | null>(null)
  const listeners: (() => void)[] = []
  let initialized = false

  async function init(onCompleted: () => void) {
    if (initialized) return
    initialized = true
    listeners.push(
      await listen<ScanProgress>(Events.scanProgress, (e) => {
        if (e.payload.scanId === scanId.value) progress.value = e.payload
      }),
      await listen<ScanResult>(Events.scanCompleted, (e) => {
        lastResult.value = e.payload
        scanId.value = null
        progress.value = null
        toast.success(e.payload.cancelled ? 'Scan cancelled' : 'Scan completed', {
          description: `${e.payload.added} added · ${e.payload.updated} updated · ${e.payload.missing} missing`,
        })
        onCompleted()
      }),
      await listen<{ scanId: string; message: string }>(Events.scanFailed, (e) => {
        scanId.value = null
        progress.value = null
        toast.error('Scan failed', { description: e.payload.message })
      }),
    )
  }

  async function start() {
    if (scanId.value) return
    const res = unwrap(await projectsApi.scan())
    if (res) {
      scanId.value = res.scanId
      progress.value = { scanId: res.scanId, visitedDirs: 0, found: 0, currentPath: '' }
    }
  }

  async function cancel() {
    if (scanId.value) await projectsApi.cancelScan(scanId.value)
  }

  return { scanId, progress, lastResult, init, start, cancel }
})
