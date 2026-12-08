import { useSyncExternalStore } from 'react'

export const RAIL_KEY = 'ft-rail-open'

const listeners = new Set<() => void>()

function read(): boolean {
  try {
    return localStorage.getItem(RAIL_KEY) !== '0'
  } catch {
    return true
  }
}

let open = read()

function emit() {
  for (const listener of listeners) listener()
}

export function setRailOpen(next: boolean) {
  open = next
  try {
    localStorage.setItem(RAIL_KEY, next ? '1' : '0')
  } catch {
    // The choice still holds for this tab when the browser refuses to store it.
  }
  emit()
}

export const toggleRail = () => setRailOpen(!open)

function subscribe(listener: () => void) {
  listeners.add(listener)
  const onStorage = (event: StorageEvent) => {
    if (event.key !== RAIL_KEY) return
    open = read()
    emit()
  }
  window.addEventListener('storage', onStorage)
  return () => {
    listeners.delete(listener)
    window.removeEventListener('storage', onStorage)
  }
}

export function useRailOpen(): boolean {
  return useSyncExternalStore(subscribe, () => open, () => true)
}
