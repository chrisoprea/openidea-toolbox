/** The operating system the app runs on. */
export type Platform = 'windows' | 'macos' | 'linux'

const PLATFORMS: readonly Platform[] = ['windows', 'macos', 'linux']

/**
 * Known synchronously from the web view's user agent, so components need not wait for IPC.
 * `?platform=` overrides it (mock backend, e2e tests of each platform's UI).
 */
function detect(): Platform {
  const forced = new URLSearchParams(globalThis.location?.search ?? '').get('platform')
  if (forced && (PLATFORMS as readonly string[]).includes(forced)) return forced as Platform
  const ua = globalThis.navigator?.userAgent ?? ''
  if (/Mac OS X|Macintosh/i.test(ua)) return 'macos'
  if (/Windows/i.test(ua)) return 'windows'
  return 'linux'
}

export const platform: Platform = detect()

/** WSL distributions, elevation and registry uninstallers exist only on Windows. */
export const isWindows = platform === 'windows'

const MAC_KEYS: Record<string, string> = { Mod: '⌘', Ctrl: '⌃', Alt: '⌥', Shift: '⇧' }

/**
 * Keyboard hint in the platform's notation: `Mod+Shift+Up` → `Ctrl+Shift+Up` on Windows/Linux,
 * `⌘⇧Up` on macOS. `Mod` is the primary modifier (Ctrl, or Command on macOS).
 */
export function shortcut(keys: string, os: Platform = platform): string {
  const parts = keys.split('+')
  if (os !== 'macos') return parts.map((k) => (k === 'Mod' ? 'Ctrl' : k)).join('+')
  return parts.map((k) => MAC_KEYS[k] ?? k).join('')
}

/** Whether the primary modifier (Ctrl, or Command on macOS) is held. */
export const isMod = (e: KeyboardEvent) => (platform === 'macos' ? e.metaKey : e.ctrlKey)
