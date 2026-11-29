// Local-first task mutations: write IndexedDB immediately, queue an op for
// the sync engine. Mirrors the server rules in `src/service/tasks.rs`.

import type { TodoDb } from '../db'
import { format, isDate, isPrivate, parse } from '../lib/todotxt'
import { ulid } from '../lib/ulid'
import type { SyncTask, Task, User } from '../types'

export interface TaskChange {
  /** Replace the task with this todo.txt line (other fields apply on top). */
  text?: string
  title?: string
  /** Markdown notes; not affected by `text`. */
  description?: string
  priority?: string | null
  done?: boolean
  start_date?: string | null
  due_date?: string | null
  projects?: string[]
  contexts?: string[]
  extra?: Record<string, string>
}

export const MAX_DESCRIPTION_CHARS = 20_000

/** Unix line endings, no trailing whitespace (same as the server). */
export function normalizeDescription(s: string): string {
  return s.replace(/\r\n?/g, '\n').trimEnd()
}

let lastSeq = 0
function nextSeq(): number {
  const now = Date.now()
  lastSeq = now > lastSeq ? now : lastSeq + 1
  return lastSeq
}

export function nowIso(): string {
  return new Date().toISOString()
}

function uniqueTags(tags: string[]): string[] {
  const out: string[] = []
  for (const raw of tags) {
    const tag = raw.trim().replace(/^[+@]+/, '')
    if (!tag || /\s/.test(tag)) throw new Error(`invalid tag: "${raw}"`)
    if (!out.some((t) => t.toLowerCase() === tag.toLowerCase())) out.push(tag)
  }
  return out
}

function setDoneState(t: Task, done: boolean, now: string) {
  if (done && !t.done) t.completed_at = now
  if (!done) t.completed_at = null
  t.done = done
}

/** The canonical todo.txt line of a task. */
export function taskText(t: Task): string {
  return format({
    done: t.done,
    priority: t.priority,
    completed_at: t.completed_at?.slice(0, 10) ?? null,
    created_at: t.created_at.slice(0, 10),
    title: t.title,
    projects: t.projects,
    contexts: t.contexts,
    due_date: t.due_date,
    start_date: t.start_date,
    extra: t.extra,
  })
}

export function applyChange(task: Task, change: TaskChange, now = nowIso()): Task {
  const t: Task = structuredClone(task)
  if (change.text !== undefined) {
    const p = parse(change.text)
    Object.assign(t, {
      title: p.title,
      priority: p.priority,
      start_date: p.start_date,
      due_date: p.due_date,
      projects: p.projects,
      contexts: p.contexts,
      extra: p.extra,
    })
    setDoneState(t, p.done, now)
  }
  if (change.title !== undefined) t.title = change.title
  if (change.description !== undefined) t.description = change.description
  if (change.priority !== undefined) t.priority = change.priority || null
  if (change.start_date !== undefined) t.start_date = change.start_date || null
  if (change.due_date !== undefined) t.due_date = change.due_date || null
  if (change.projects !== undefined) t.projects = change.projects
  if (change.contexts !== undefined) t.contexts = change.contexts
  if (change.extra !== undefined) t.extra = change.extra
  if (change.done !== undefined) setDoneState(t, change.done, now)

  t.title = t.title.split(/\s+/).filter(Boolean).join(' ')
  if (!t.title) throw new Error('A task needs a title')
  t.description = normalizeDescription(t.description ?? '')
  if ([...t.description].length > MAX_DESCRIPTION_CHARS) {
    throw new Error(`The description is limited to ${MAX_DESCRIPTION_CHARS} characters`)
  }
  if (t.priority !== null && !/^[A-Z]$/.test(t.priority)) throw new Error('Priority must be a letter A-Z')
  for (const d of [t.due_date, t.start_date]) {
    if (d !== null && !isDate(d)) throw new Error(`Invalid date: ${d}`)
  }
  t.projects = uniqueTags(t.projects)
  t.contexts = uniqueTags(t.contexts)
  t.is_private = isPrivate(t.contexts)
  t.updated_at = now
  t.text = taskText(t)
  return t
}

export function toSyncTask(t: Task): SyncTask {
  return {
    id: t.id,
    title: t.title,
    description: t.description,
    priority: t.priority,
    done: t.done,
    completed_at: t.completed_at,
    created_at: t.created_at,
    start_date: t.start_date,
    due_date: t.due_date,
    projects: t.projects,
    contexts: t.contexts,
    extra: t.extra,
  }
}

async function saveAndQueue(db: TodoDb, t: Task): Promise<Task> {
  await db.transaction('rw', db.tasks, db.outbox, async () => {
    await db.tasks.put(t)
    await db.outbox.put({
      task_id: t.id,
      seq: nextSeq(),
      op: { op_id: ulid(), type: 'upsert', task: toSyncTask(t), updated_at: t.updated_at },
    })
  })
  return t
}

export async function createTask(db: TodoDb, me: User, text: string, extra: TaskChange = {}): Promise<Task> {
  const now = nowIso()
  const blank: Task = {
    id: ulid(),
    owner_id: me.id,
    title: '',
    description: '',
    priority: null,
    done: false,
    completed_at: null,
    created_at: now,
    start_date: null,
    due_date: null,
    projects: [],
    contexts: [],
    extra: {},
    is_private: false,
    updated_at: now,
    rev: 0,
    deleted_at: null,
    text: '',
  }
  return saveAndQueue(db, applyChange(blank, { text, ...extra }, now))
}

async function load(db: TodoDb, id: string): Promise<Task> {
  const t = await db.tasks.get(id)
  if (!t) throw new Error('Task not found')
  return t
}

export async function updateTask(db: TodoDb, id: string, change: TaskChange): Promise<Task> {
  return saveAndQueue(db, applyChange(await load(db, id), change))
}

export async function setDone(db: TodoDb, id: string, done: boolean): Promise<Task> {
  return updateTask(db, id, { done })
}

export async function deleteTask(db: TodoDb, id: string): Promise<void> {
  await load(db, id)
  await db.transaction('rw', db.tasks, db.outbox, async () => {
    await db.tasks.delete(id)
    await db.outbox.put({
      task_id: id,
      seq: nextSeq(),
      op: { op_id: ulid(), type: 'delete', task_id: id, updated_at: nowIso() },
    })
  })
}
