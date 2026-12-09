import { invoke } from '@tauri-apps/api/core'

export type ErrorCode =
  | 'VALIDATION_ERROR' | 'NOT_FOUND' | 'PERMISSION_DENIED' | 'IO_ERROR' | 'PROCESS_ERROR'
  | 'NETWORK_ERROR' | 'DATABASE_ERROR' | 'INTEGRATION_ERROR' | 'UNSUPPORTED_CAPABILITY' | 'UPDATE_ERROR'
  | 'UNKNOWN_ERROR'

export interface AppError {
  code: ErrorCode
  message: string
  details?: string
}

export type ApiResult<T> =
  | { success: true; data: T; error: null }
  | { success: false; data: null; error: AppError }

export function toAppError(raw: unknown): AppError {
  if (raw && typeof raw === 'object' && 'code' in raw && 'message' in raw) {
    return raw as AppError
  }
  return { code: 'UNKNOWN_ERROR', message: typeof raw === 'string' ? raw : 'Unexpected error' }
}

/** Typed IPC call returning a `{ success, data, error }` envelope instead of throwing. */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<ApiResult<T>> {
  try {
    return { success: true, data: await invoke<T>(command, args), error: null }
  } catch (raw) {
    return { success: false, data: null, error: toAppError(raw) }
  }
}
