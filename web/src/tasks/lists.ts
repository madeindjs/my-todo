import type { Task } from '../types'

export type ListName = 'today' | 'upcoming' | 'all' | 'private' | 'done'

export interface ListQuery {
  list: ListName
  project?: string
  context?: string
}

/** Today's date (local time) as YYYY-MM-DD. */
export function localToday(d = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

const hasTag = (tags: string[], name: string) => tags.some((t) => t.toLowerCase() === name.toLowerCase())

export function sortTasks(tasks: Task[]): Task[] {
  const key = (s: string | null) => s ?? '￿'
  return [...tasks].sort(
    (a, b) =>
      key(a.due_date).localeCompare(key(b.due_date)) ||
      key(a.priority).localeCompare(key(b.priority)) ||
      a.created_at.localeCompare(b.created_at),
  )
}

export function filterTasks(tasks: Task[], q: ListQuery, today = localToday()): Task[] {
  const started = (t: Task) => t.start_date === null || t.start_date <= today
  const inList: Record<ListName, (t: Task) => boolean> = {
    today: (t) => !t.done && started(t),
    upcoming: (t) => !t.done && !started(t),
    all: (t) => !t.done,
    private: (t) => !t.done && t.is_private,
    done: (t) => t.done,
  }
  const result = tasks.filter(
    (t) =>
      !t.deleted_at &&
      inList[q.list](t) &&
      (!q.project || hasTag(t.projects, q.project)) &&
      (!q.context || hasTag(t.contexts, q.context)),
  )
  if (q.list === 'done') {
    return result.sort((a, b) => (b.completed_at ?? '').localeCompare(a.completed_at ?? ''))
  }
  return sortTasks(result)
}

/** Distinct tag names over open tasks, merged case-insensitively. */
export function tagCounts(tasks: Task[], kind: 'projects' | 'contexts'): { name: string; count: number }[] {
  const counts = new Map<string, { name: string; count: number }>()
  for (const t of tasks) {
    if (t.done || t.deleted_at) continue
    for (const name of t[kind]) {
      const entry = counts.get(name.toLowerCase())
      if (entry) entry.count++
      else counts.set(name.toLowerCase(), { name, count: 1 })
    }
  }
  return [...counts.values()].sort((a, b) => a.name.localeCompare(b.name))
}

export function dueStatus(t: Task, today = localToday()): 'overdue' | 'today' | 'later' | null {
  if (t.done || !t.due_date) return null
  if (t.due_date < today) return 'overdue'
  if (t.due_date === today) return 'today'
  return 'later'
}
