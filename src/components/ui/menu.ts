import type { Component } from 'vue'

export interface MenuEntry {
  kind?: 'item' | 'separator'
  label?: string
  icon?: Component
  danger?: boolean
  disabled?: boolean
  /** Keyboard hint shown on the right, e.g. `Ctrl+C`. */
  shortcut?: string
  action?: () => void
  children?: MenuEntry[]
}

export const separator: MenuEntry = { kind: 'separator' }

/** Never taller than the room Reka measured around the trigger: long menus scroll instead of overflowing. */
export const menuContentClass =
  'floating anim-pop z-50 min-w-48 max-w-[calc(100vw-24px)] overflow-y-auto p-1 ' +
  'max-h-[var(--reka-dropdown-menu-content-available-height,var(--reka-context-menu-content-available-height,100vh))]'

/** Space kept between a menu and the window edges (the popup has a rounded border). */
export const menuCollisionPadding = 12
export const menuItemClass =
  'flex h-[30px] shrink-0 cursor-default items-center gap-2.5 rounded-[7px] px-2.5 text-[13px] outline-none transition-colors duration-100 ' +
  'data-[highlighted]:bg-fill-strong data-[disabled]:opacity-35 [&_svg]:size-[15px] [&_svg]:text-fg-muted'
