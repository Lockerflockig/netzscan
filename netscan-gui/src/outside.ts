// Klick außerhalb eines Elements (oder Escape) schließt Popover.

import { onBeforeUnmount, onMounted, type Ref } from 'vue'

export function useOutside(el: Ref<HTMLElement | undefined>, close: () => void) {
  const down = (e: MouseEvent) => {
    if (el.value && !el.value.contains(e.target as Node)) close()
  }
  const key = (e: KeyboardEvent) => {
    if (e.key === 'Escape') close()
  }
  onMounted(() => {
    window.addEventListener('mousedown', down)
    window.addEventListener('keydown', key)
  })
  onBeforeUnmount(() => {
    window.removeEventListener('mousedown', down)
    window.removeEventListener('keydown', key)
  })
}
