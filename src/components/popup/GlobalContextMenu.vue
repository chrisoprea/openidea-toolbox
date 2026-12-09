<script setup lang="ts">
import { shortcut } from '@/lib/platform'
import { nextTick, ref } from 'vue'
import { useEventListener } from '@vueuse/core'
import { useI18n } from 'vue-i18n'
import { menuContentClass, menuItemClass } from '@/components/ui/menu'
import { readClipboardText } from '@/lib/clipboard'

/**
 * Replaces the browser's own right-click menu everywhere. Rows with a `ContextMenu` open
 * theirs (they mark the event handled); text fields get Cut/Copy/Paste; anything else gets
 * nothing, like a native desktop app. In development, Shift+right-click keeps the browser menu
 * for the inspector.
 */
const { t } = useI18n()
const open = ref(false)
const pos = ref({ x: 0, y: 0 })
const menu = ref<HTMLElement | null>(null)
let field: HTMLInputElement | HTMLTextAreaElement | null = null
const state = ref({ selection: false, editable: false })

const isText = (el: EventTarget | null): el is HTMLInputElement | HTMLTextAreaElement =>
  el instanceof HTMLTextAreaElement ||
  (el instanceof HTMLInputElement && ['text', 'search', 'url', 'email', 'password', 'number', 'tel', ''].includes(el.type))

useEventListener(document, 'contextmenu', async (e: MouseEvent) => {
  if (import.meta.env.DEV && e.shiftKey) return
  if (e.defaultPrevented) return // a component menu handled it
  e.preventDefault()
  const target = e.target instanceof Element ? e.target.closest('input, textarea') : null
  if (!isText(target)) return close()
  field = target
  field.focus()
  state.value = {
    selection: (field.selectionStart ?? 0) !== (field.selectionEnd ?? 0) && field.type !== 'password',
    editable: !field.readOnly && !field.disabled,
  }
  pos.value = { x: e.clientX, y: e.clientY }
  open.value = true
  await nextTick()
  // Keep the menu inside the window.
  const r = menu.value?.getBoundingClientRect()
  if (r) {
    pos.value = {
      x: Math.max(4, Math.min(pos.value.x, window.innerWidth - r.width - 4)),
      y: Math.max(4, Math.min(pos.value.y, window.innerHeight - r.height - 4)),
    }
  }
})

function close() {
  open.value = false
}

useEventListener(document, 'pointerdown', (e) => {
  if (open.value && !menu.value?.contains(e.target as Node)) close()
}, { capture: true })
useEventListener(document, 'keydown', (e) => { if (e.key === 'Escape' && open.value) (close(), e.stopPropagation()) }, { capture: true })
useEventListener(window, 'blur', close)
useEventListener(window, 'resize', close)

async function run(action: 'undo' | 'cut' | 'copy' | 'paste' | 'selectAll') {
  const el = field
  close()
  if (!el) return
  el.focus()
  if (action === 'paste') {
    const text = await readClipboardText()
    // insertText keeps undo history and fires `input`, so v-model updates.
    if (text) document.execCommand('insertText', false, text)
  } else if (action === 'selectAll') {
    el.select()
  } else {
    document.execCommand(action)
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      ref="menu"
      role="menu"
      :class="menuContentClass"
      class="fixed"
      :style="{ left: `${pos.x}px`, top: `${pos.y}px` }"
      @mousedown.prevent
    >
      <button v-if="state.editable" role="menuitem" :class="[menuItemClass, 'w-full hover:bg-fill-strong']" @click="run('undo')">
        {{ t('edit.undo') }}<span class="ml-auto pl-4 text-[11.5px] text-fg-faint">{{ shortcut('Mod+Z') }}</span>
      </button>
      <div v-if="state.editable" class="mx-2 my-1 h-px bg-separator" />
      <button
        v-if="state.editable"
        role="menuitem"
        :disabled="!state.selection"
        :class="[menuItemClass, 'w-full enabled:hover:bg-fill-strong disabled:opacity-35']"
        @click="run('cut')"
      >
        {{ t('edit.cut') }}<span class="ml-auto pl-4 text-[11.5px] text-fg-faint">{{ shortcut('Mod+X') }}</span>
      </button>
      <button
        role="menuitem"
        :disabled="!state.selection"
        :class="[menuItemClass, 'w-full enabled:hover:bg-fill-strong disabled:opacity-35']"
        @click="run('copy')"
      >
        {{ t('edit.copy') }}<span class="ml-auto pl-4 text-[11.5px] text-fg-faint">{{ shortcut('Mod+C') }}</span>
      </button>
      <button v-if="state.editable" role="menuitem" :class="[menuItemClass, 'w-full hover:bg-fill-strong']" @click="run('paste')">
        {{ t('edit.paste') }}<span class="ml-auto pl-4 text-[11.5px] text-fg-faint">{{ shortcut('Mod+V') }}</span>
      </button>
      <div class="mx-2 my-1 h-px bg-separator" />
      <button role="menuitem" :class="[menuItemClass, 'w-full hover:bg-fill-strong']" @click="run('selectAll')">
        {{ t('edit.selectAll') }}<span class="ml-auto pl-4 text-[11.5px] text-fg-faint">{{ shortcut('Mod+A') }}</span>
      </button>
    </div>
  </Teleport>
</template>
