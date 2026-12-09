import { toast } from 'vue-sonner'
import type { ApiResult } from './ipc'

const MISSING_COMMAND = /^Command (\S+) not found/

/**
 * Shows an error toast for a failed result; returns the data or null.
 * Identical errors share a toast id so they replace each other instead of stacking;
 * commands the backend doesn't implement yet collapse into a single toast.
 */
export function unwrap<T>(res: ApiResult<T>, successMessage?: string): T | null {
  if (!res.success) {
    const missing = MISSING_COMMAND.exec(res.error.message)
    if (missing) {
      toast.error('Not available yet', { id: 'missing-command', description: `Backend command “${missing[1]}” is not implemented.` })
    } else {
      toast.error(res.error.message, { id: `${res.error.code}:${res.error.message}`, description: res.error.code })
    }
    return null
  }
  if (successMessage) toast.success(successMessage)
  return res.data
}
