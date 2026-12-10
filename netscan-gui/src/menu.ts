// Rechtsklick-Menü: ein einziges, globales Menü; Einträge dürfen Untermenüs haben.

import { reactive } from 'vue'

export interface MenuItem {
  label?: string
  hint?: string
  icon?: string
  action?: () => void
  disabled?: boolean
  children?: MenuItem[]
  /** Trennlinie statt Eintrag. */
  separator?: boolean
  /** Überschrift (nicht wählbar). */
  head?: string
}

export const menu = reactive({ open: false, x: 0, y: 0, items: [] as MenuItem[] })

export function openMenu(e: MouseEvent | { clientX: number; clientY: number }, items: MenuItem[]) {
  if ('preventDefault' in e) e.preventDefault()
  Object.assign(menu, { open: true, x: e.clientX, y: e.clientY, items })
}

/** Menü an einem Element öffnen (Tastatur: Kontextmenü-Taste, Umschalt+F10). */
export function openMenuAt(el: HTMLElement, items: MenuItem[]) {
  const r = el.getBoundingClientRect()
  openMenu({ clientX: r.left + 24, clientY: r.bottom - 4 }, items)
}

export function closeMenu() {
  menu.open = false
}
