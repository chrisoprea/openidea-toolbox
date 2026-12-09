<script setup lang="ts">
import {
  ContextMenuContent, ContextMenuItem, ContextMenuPortal, ContextMenuRoot, ContextMenuSeparator,
  ContextMenuSub, ContextMenuSubContent, ContextMenuSubTrigger, ContextMenuTrigger,
} from 'reka-ui'
import { ChevronRight } from 'lucide-vue-next'
import { menuCollisionPadding, menuContentClass, menuItemClass, type MenuEntry } from './menu'

import { ref } from 'vue'

/**
 * Right-click menu for the wrapped element; same look and entries as the ⋮ `Menu`.
 * Lists pass `resolve` instead of `items`: one menu serves every row, built from the
 * clicked element (returning null leaves the click to the app-wide handler).
 */
const props = defineProps<{ items?: MenuEntry[]; resolve?: (target: Element) => MenuEntry[] | null }>()
const resolved = ref<MenuEntry[]>([])

function onContextMenu(e: MouseEvent) {
  if (!props.resolve) return
  const entries = e.target instanceof Element ? props.resolve(e.target) : null
  if (!entries?.length) {
    // Not on a row: keep Reka from opening an empty menu and the browser from opening its own.
    e.preventDefault()
    e.stopPropagation()
    return
  }
  resolved.value = entries
}
</script>

<template>
  <ContextMenuRoot :modal="false">
    <ContextMenuTrigger as-child @contextmenu.capture="onContextMenu"><slot /></ContextMenuTrigger>
    <ContextMenuPortal>
      <ContextMenuContent :class="menuContentClass" :collision-padding="menuCollisionPadding">
        <template v-for="(entry, i) in (resolve ? resolved : items ?? [])" :key="i">
          <ContextMenuSeparator v-if="entry.kind === 'separator'" class="mx-2 my-1 h-px bg-separator" />
          <ContextMenuSub v-else-if="entry.children?.length">
            <ContextMenuSubTrigger :class="menuItemClass">
              <component :is="entry.icon" v-if="entry.icon" />{{ entry.label }}<ChevronRight class="ml-auto" />
            </ContextMenuSubTrigger>
            <ContextMenuPortal>
              <ContextMenuSubContent :class="menuContentClass" :side-offset="4" :collision-padding="menuCollisionPadding">
                <ContextMenuItem v-for="child in entry.children" :key="child.label" :class="menuItemClass" @select="child.action?.()">
                  {{ child.label }}
                </ContextMenuItem>
              </ContextMenuSubContent>
            </ContextMenuPortal>
          </ContextMenuSub>
          <ContextMenuItem
            v-else
            :class="[menuItemClass, entry.danger && '!text-danger [&_svg]:!text-danger']"
            :disabled="entry.disabled"
            @select="entry.action?.()"
          >
            <component :is="entry.icon" v-if="entry.icon" />{{ entry.label }}
            <span v-if="entry.shortcut" class="ml-auto pl-4 text-[11.5px] text-fg-faint">{{ entry.shortcut }}</span>
          </ContextMenuItem>
        </template>
      </ContextMenuContent>
    </ContextMenuPortal>
  </ContextMenuRoot>
</template>
