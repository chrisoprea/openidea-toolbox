import { useI18n } from 'vue-i18n'
import {
  Copy, ExternalLink, FolderOpen, Pencil, Pin, PinOff, Play, Star, StarOff, SquareTerminal, Trash2,
} from 'lucide-vue-next'
import { toast } from 'vue-sonner'
import { separator, type MenuEntry } from '@/components/ui/menu'
import { unwrap } from '@/lib/notify'
import { useProductStore } from '@/features/products/store'
import type { ProjectDto } from '@/types/dto'
import { projectsApi } from './api'
import { useProjectStore } from './store'
import { platform } from '@/lib/platform'

/** Builds the per-project action menu. Dialog-backed actions are delegated to callbacks. */
export function useProjectActions(callbacks: { edit: (p: ProjectDto) => void; remove: (p: ProjectDto) => void }) {
  const { t } = useI18n()
  const store = useProjectStore()
  const products = useProductStore()

  function menu(p: ProjectDto): MenuEntry[] {
    const targets = products.launchTargets(p)
    const openIn: MenuEntry[] = targets.flatMap(({ product, installations }) =>
      installations.map((i) => ({
        label: installations.length > 1 ? `${product.displayName} — ${i.displayName}` : product.displayName,
        action: () => store.open(p, i.id),
      })))

    return [
      { label: t('projects.actions.open'), icon: Play, action: () => store.open(p), disabled: p.missing },
      { label: t('projects.actions.openIn'), icon: ExternalLink, children: openIn, disabled: !openIn.length },
      separator,
      { label: t('projects.actions.explorer', { app: t(`fileManager.${platform}`) }), icon: FolderOpen, disabled: Boolean(p.remote), action: async () => unwrap(await projectsApi.openExplorer(p.id)) },
      { label: t('projects.actions.terminal'), icon: SquareTerminal, disabled: Boolean(p.remote), action: async () => unwrap(await projectsApi.openTerminal(p.id)) },
      {
        label: t('projects.actions.copyPath'), icon: Copy,
        action: async () => {
          await navigator.clipboard.writeText(p.path)
          toast.success(t('projects.pathCopied'))
        },
      },
      { label: t('projects.actions.gitRemote'), icon: ExternalLink, disabled: !p.gitRemoteUrl, action: async () => unwrap(await projectsApi.openGitRemote(p.id)) },
      separator,
      { label: p.isFavorite ? t('projects.actions.unfavorite') : t('projects.actions.favorite'), icon: p.isFavorite ? StarOff : Star, action: () => store.toggleFavorite(p) },
      { label: p.isPinned ? t('projects.actions.unpin') : t('projects.actions.pin'), icon: p.isPinned ? PinOff : Pin, action: () => store.togglePinned(p) },
      { label: t('projects.actions.edit'), icon: Pencil, action: () => callbacks.edit(p) },
      separator,
      { label: t('projects.actions.remove'), icon: Trash2, danger: true, action: () => callbacks.remove(p) },
    ]
  }

  return { menu }
}
