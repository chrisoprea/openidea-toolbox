import { call } from '@/lib/ipc'
import type { DetectionReport, InstallationDto, LaunchAccepted, ProductDto } from '@/types/dto'

export const productsApi = {
  list: () => call<ProductDto[]>('products_list'),
  detect: () => call<DetectionReport[]>('products_detect'),
  openDownload: (productKey: string) => call<null>('products_open_download', { productKey }),
}

export const installationsApi = {
  list: (productKey?: string) => call<InstallationDto[]>('installations_list', { productKey: productKey ?? null }),
  register: (productKey: string, executablePath: string) =>
    call<InstallationDto>('installations_register', { productKey, executablePath }),
  rename: (id: string, name: string) => call<InstallationDto>('installations_rename', { id, name }),
  setDefault: (id: string) => call<InstallationDto>('installations_set_default', { id }),
  setLaunchArgs: (id: string, args: string[]) => call<InstallationDto>('installations_set_launch_args', { id, args }),
  remove: (id: string) => call<null>('installations_remove', { id }),
  launch: (installationId: string, projectId?: string) =>
    call<LaunchAccepted>('installations_launch', { installationId, projectId: projectId ?? null }),
  reorder: (ids: string[]) => call<null>('installations_reorder', { ids }),
  runAsAdmin: (id: string) => call<null>('installations_run_as_admin', { id }),
  reveal: (id: string) => call<null>('installations_reveal', { id }),
  /** `removed`: deleted right away; `started`: the product's own uninstaller is running. */
  uninstall: (id: string) => call<'removed' | 'started'>('installations_uninstall', { id }),
}
