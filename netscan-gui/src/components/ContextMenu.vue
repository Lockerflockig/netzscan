<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import Icon from './Icon.vue'
import { closeMenu, menu, type MenuItem } from '../menu'

const root = ref<HTMLElement>()
const sub = ref<HTMLElement>()
const subIndex = ref(-1)
const pos = ref({ x: 0, y: 0 })
const subPos = ref({ x: 0, y: 0 })

/** Im Fenster halten. */
function clamp(x: number, y: number, el: HTMLElement) {
  const r = el.getBoundingClientRect()
  return { x: Math.max(4, Math.min(x, window.innerWidth - r.width - 4)), y: Math.max(4, Math.min(y, window.innerHeight - r.height - 4)) }
}

watch(
  () => [menu.open, menu.x, menu.y, menu.items],
  async () => {
    subIndex.value = -1
    if (!menu.open) return
    pos.value = { x: menu.x, y: menu.y }
    await nextTick()
    if (!root.value) return
    pos.value = clamp(menu.x, menu.y, root.value)
    focusIn(root.value, 0)
  },
)

function items(el: HTMLElement) {
  return [...el.querySelectorAll<HTMLElement>(':scope > [role="menuitem"]')]
}
function focusIn(el: HTMLElement, i: number) {
  const list = items(el)
  list[(i + list.length) % list.length]?.focus()
}

async function openSub(i: number, ev?: Event) {
  const item = menu.items[i]
  if (!item?.children || item.disabled) return
  subIndex.value = i
  await nextTick()
  const anchor = (ev?.currentTarget as HTMLElement | undefined) ?? items(root.value!)[visibleIndex(i)]
  if (!anchor || !sub.value) return
  const r = anchor.getBoundingClientRect()
  const w = sub.value.getBoundingClientRect().width
  const x = r.right + w > window.innerWidth ? r.left - w : r.right
  subPos.value = clamp(x, r.top - 4, sub.value)
  if (!ev || ev.type === 'keydown' || ev.type === 'click') focusIn(sub.value, 0)
}

/** Index unter den wählbaren Einträgen (ohne Trennlinien und Überschriften). */
function visibleIndex(i: number) {
  return menu.items.slice(0, i).filter((m) => !m.separator && !m.head).length
}

function run(item: MenuItem) {
  if (item.disabled || !item.action) return
  closeMenu()
  item.action()
}

function onKey(e: KeyboardEvent, list: HTMLElement | undefined, inSub: boolean) {
  if (!list) return
  const all = items(list)
  const i = all.indexOf(document.activeElement as HTMLElement)
  if (e.key === 'ArrowDown') focusIn(list, i + 1)
  else if (e.key === 'ArrowUp') focusIn(list, i - 1)
  else if (e.key === 'Home') focusIn(list, 0)
  else if (e.key === 'End') focusIn(list, all.length - 1)
  else if (e.key === 'Escape' || (inSub && e.key === 'ArrowLeft')) {
    if (inSub) {
      const back = visibleIndex(subIndex.value)
      subIndex.value = -1
      focusIn(root.value!, back)
    } else closeMenu()
  } else return
  e.preventDefault()
  e.stopPropagation()
}

function onDown(e: MouseEvent) {
  const t = e.target as Node
  if (menu.open && !root.value?.contains(t) && !sub.value?.contains(t)) closeMenu()
}
onMounted(() => {
  window.addEventListener('mousedown', onDown, true)
  window.addEventListener('blur', closeMenu)
  window.addEventListener('resize', closeMenu)
})
onBeforeUnmount(() => {
  window.removeEventListener('mousedown', onDown, true)
  window.removeEventListener('blur', closeMenu)
  window.removeEventListener('resize', closeMenu)
})
</script>

<template>
  <template v-if="menu.open">
    <div ref="root" class="menu" role="menu" :style="{ left: pos.x + 'px', top: pos.y + 'px' }" @keydown="onKey($event, root, false)" @contextmenu.prevent>
      <template v-for="(item, i) in menu.items" :key="i">
        <hr v-if="item.separator" />
        <div v-else-if="item.head" class="head">{{ item.head }}</div>
        <button
          v-else
          role="menuitem"
          tabindex="-1"
          :aria-disabled="item.disabled ? 'true' : undefined"
          :aria-haspopup="item.children ? 'menu' : undefined"
          :aria-expanded="item.children ? subIndex === i : undefined"
          @mouseenter="item.children ? openSub(i, $event) : (subIndex = -1)"
          @click="item.children ? openSub(i, $event) : run(item)"
          @keydown.right.prevent="openSub(i, $event)"
          @keydown.enter.prevent="item.children ? openSub(i, $event) : run(item)"
          @keydown.space.prevent="item.children ? openSub(i, $event) : run(item)"
        >
          <Icon v-if="item.icon" :name="item.icon" :size="15" />
          <span v-else style="width: 15px" />
          <span>{{ item.label }}</span>
          <span v-if="item.hint" class="hint">{{ item.hint }}</span>
          <Icon v-if="item.children" name="right" :size="14" style="margin-left: auto" />
        </button>
      </template>
    </div>
    <div
      v-if="subIndex >= 0 && menu.items[subIndex]?.children"
      ref="sub"
      class="menu"
      role="menu"
      :style="{ left: subPos.x + 'px', top: subPos.y + 'px' }"
      @keydown="onKey($event, sub, true)"
      @contextmenu.prevent
    >
      <template v-for="(item, j) in menu.items[subIndex].children" :key="j">
        <hr v-if="item.separator" />
        <div v-else-if="item.head" class="head">{{ item.head }}</div>
        <button
          v-else
          role="menuitem"
          tabindex="-1"
          :aria-disabled="item.disabled ? 'true' : undefined"
          @click="run(item)"
          @keydown.enter.prevent="run(item)"
          @keydown.space.prevent="run(item)"
        >
          <Icon v-if="item.icon" :name="item.icon" :size="15" />
          <span v-else style="width: 15px" />
          <span>{{ item.label }}</span>
          <span v-if="item.hint" class="hint mono">{{ item.hint }}</span>
        </button>
      </template>
    </div>
  </template>
</template>
