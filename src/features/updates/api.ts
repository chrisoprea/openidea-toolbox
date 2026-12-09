import { call } from '@/lib/ipc'
import type { InstallationDto, ToolboxUpdateDto, UpdateStatusDto } from '@/types/dto'

export const updatesApi = {
  status: () => call<UpdateStatusDto[]>('updates_get_status'),
  check: () => call<UpdateStatusDto[]>('updates_check'),
  /** Downloads, verifies and installs a product that is not installed yet. */
  get: (productKey: string) => call<InstallationDto[]>('products_install', { productKey }),
  install: (installationId: string) => call<UpdateStatusDto>('updates_install', { installationId }),
  toolboxCheck: () => call<ToolboxUpdateDto>('toolbox_update_check'),
  toolboxInstall: () => call<null>('toolbox_update_install'),
}
