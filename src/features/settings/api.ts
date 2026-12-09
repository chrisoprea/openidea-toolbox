import { call } from '@/lib/ipc'
import type { SettingsDto, StorageInfo } from '@/types/dto'

export const settingsApi = {
  get: () => call<SettingsDto>('settings_get'),
  update: (settings: SettingsDto) => call<SettingsDto>('settings_update', { settings }),
  storage: () => call<StorageInfo>('storage_info'),
  backup: (path: string) => call<string>('storage_backup', { path }),
}
