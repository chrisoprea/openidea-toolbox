import { describe, expect, it } from 'vitest'
import { shortcut } from './platform'

describe('shortcut', () => {
  it('uses Ctrl on Windows and Linux', () => {
    expect(shortcut('Mod+Shift+Up', 'windows')).toBe('Ctrl+Shift+Up')
    expect(shortcut('Alt+1', 'linux')).toBe('Alt+1')
  })
  it('uses symbols on macOS', () => {
    expect(shortcut('Mod+Shift+Up', 'macos')).toBe('⌘⇧Up')
    expect(shortcut('Alt+1', 'macos')).toBe('⌥1')
  })
})
