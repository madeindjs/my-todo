import type { TaskEvent } from '../types'

const show = (v: unknown) => (v === null || v === undefined || v === '' ? '—' : Array.isArray(v) ? v.join(', ') || '—' : String(v))

/** A one-line, human description of a history event. */
export function describeEvent(e: TaskEvent): string {
  const c = e.changes as Record<string, [unknown, unknown]>
  switch (e.kind) {
    case 'created':
      return 'Created'
    case 'renamed':
      return `Renamed “${show(c.title?.[0])}” → “${show(c.title?.[1])}”`
    case 'description_changed':
      if (!c.description?.[0]) return 'Added a description'
      if (!c.description?.[1]) return 'Removed the description'
      return 'Edited the description'
    case 'completed':
      return 'Completed'
    case 'reopened':
      return 'Reopened'
    case 'dates_changed':
      return Object.entries(c)
        .map(([k, [a, b]]) => `${k === 'due_date' ? 'Due' : 'Start'} ${show(a)} → ${show(b)}`)
        .join(', ')
    case 'priority_changed':
      return `Priority ${show(c.priority?.[0])} → ${show(c.priority?.[1])}`
    case 'tags_changed':
      return Object.entries(c)
        .map(([k, [a, b]]) => `${k === 'projects' ? 'Projects' : 'Contexts'} ${show(a)} → ${show(b)}`)
        .join(', ')
    case 'privacy_changed':
      return c.is_private?.[1] ? 'Made private' : 'Shared with everyone'
    case 'deleted':
      return 'Deleted'
    case 'restored':
      return 'Restored'
    default:
      return e.kind.replace(/_/g, ' ')
  }
}

export function relativeTime(iso: string, now = Date.now()): string {
  const s = Math.round((now - Date.parse(iso)) / 1000)
  if (s < 60) return 'just now'
  if (s < 3600) return `${Math.floor(s / 60)} min ago`
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`
  if (s < 7 * 86400) return `${Math.floor(s / 86400)} d ago`
  return new Date(iso).toLocaleDateString()
}
