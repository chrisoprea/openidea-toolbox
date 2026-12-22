/** Selectable icons by group; the very first is the default. Drawn by design/icons.mjs. */
export const iconGroups = {
  box: [
    'lid-cube', 'box', 'handle', 'case', 'modules', 'code', 'launcher', 'ridge', 'laptop',
  ],
  isometric: [
    'iso-ridge', 'iso-code', 'iso-nut', 'iso-drawers', 'iso-notch', 'iso-lifted', 'lid-plain',
    'lid-slot', 'lid-latch', 'lid-overhang', 'lid-panel', 'lid-split', 'lid-orange',
    'lid-tower', 'lid-open', 'lid-slabs', 'lid-socket',
  ],
  other: [
    'alt-flat', 'alt-terminal', 'alt-four', 'alt-wrench', 'alt-monogram', 'alt-brackets',
    'alt-pixel', 'alt-glass', 'classic',
  ],
} as const

export type IconKey = (typeof iconGroups)[keyof typeof iconGroups][number]
export const DEFAULT_ICON: IconKey = 'lid-cube'

const files = import.meta.glob<string>('../assets/icons/*.svg', { eager: true, import: 'default', query: '?url' })

/** The icon's image for a light or dark background; one without a dark version suits both. */
export function iconUrl(key: IconKey, dark: boolean): string {
  const light = files[`../assets/icons/${key}.svg`]!
  return dark ? (files[`../assets/icons/${key}-dark.svg`] ?? light) : light
}
