// The app-wide sync engine and its triggers.
import { db } from '../db'
import { api } from '../api/client'
import { SyncEngine } from './engine'

export const engine = new SyncEngine(db, api)

let timer: ReturnType<typeof setTimeout> | undefined

/** Debounced sync after a local change. */
export function scheduleSync(delay = 300) {
  clearTimeout(timer)
  timer = setTimeout(() => void engine.sync(), delay)
  void engine.refreshPending()
}

let started = false

export function startAutoSync() {
  if (started) return
  started = true
  window.addEventListener('online', () => scheduleSync(0))
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') scheduleSync(0)
  })
  setInterval(() => {
    if (navigator.onLine) void engine.sync()
  }, 30_000)
  scheduleSync(0)
}
