import Dexie, { type Table } from 'dexie'
import type { Op, Task, TaskEvent, User } from '../types'

/** One pending operation per task (later edits replace earlier ones). */
export interface OutboxEntry {
  task_id: string
  /** Insertion order, so ops are pushed in the order they were made. */
  seq: number
  op: Op
}

export interface HistoryEntry {
  task_id: string
  events: TaskEvent[]
}

interface MetaEntry {
  key: string
  value: unknown
}

export class TodoDb extends Dexie {
  tasks!: Table<Task, string>
  outbox!: Table<OutboxEntry, string>
  history!: Table<HistoryEntry, string>
  meta!: Table<MetaEntry, string>

  constructor(name = 'my-todo') {
    super(name)
    this.version(1).stores({
      tasks: 'id, rev, due_date',
      outbox: 'task_id, seq',
      history: 'task_id',
      meta: 'key',
    })
    // v2: tasks gained a Markdown `description`.
    this.version(2).upgrade((tx) =>
      tx
        .table('tasks')
        .toCollection()
        .modify((t: Partial<Task>) => {
          t.description ??= ''
        }),
    )
  }

  async getCursor(): Promise<number> {
    return ((await this.meta.get('cursor'))?.value as number | undefined) ?? 0
  }

  async setCursor(cursor: number): Promise<void> {
    await this.meta.put({ key: 'cursor', value: cursor })
  }

  async getMe(): Promise<User | null> {
    return ((await this.meta.get('me'))?.value as User | undefined) ?? null
  }

  async setMe(user: User | null): Promise<void> {
    await this.meta.put({ key: 'me', value: user })
  }

  /** Forget everything (another user logs in on this device). */
  async reset(): Promise<void> {
    await this.transaction('rw', [this.tasks, this.outbox, this.history, this.meta], async () => {
      await Promise.all([this.tasks.clear(), this.outbox.clear(), this.history.clear(), this.meta.clear()])
    })
  }
}

export const db = new TodoDb()
