// Pushes the outbox, then pulls server changes since the last cursor.
// Conflicts are resolved by the server (last-write-wins per task); the
// engine applies whatever version the server reports.

import { reactive } from 'vue'
import type { TodoDb } from '../db'
import type { Op, OpResult, PullPage, Task } from '../types'

export interface SyncApi {
  push(ops: Op[]): Promise<OpResult[]>
  pull(since: number): Promise<PullPage>
}

export interface SyncState {
  syncing: boolean
  pending: number
  lastError: string | null
  lastSyncAt: string | null
}

const PUSH_BATCH = 100

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

export class SyncEngine {
  readonly state: SyncState = reactive({ syncing: false, pending: 0, lastError: null, lastSyncAt: null })
  private running: Promise<void> | null = null
  private again = false

  private readonly db: TodoDb
  private readonly api: SyncApi

  constructor(db: TodoDb, api: SyncApi) {
    this.db = db
    this.api = api
  }

  /** Runs a sync; concurrent calls coalesce into one extra run. */
  sync(): Promise<void> {
    if (this.running) {
      this.again = true
      return this.running
    }
    this.running = (async () => {
      try {
        do {
          this.again = false
          await this.runOnce()
        } while (this.again)
      } finally {
        this.running = null
      }
    })()
    return this.running
  }

  async refreshPending(): Promise<void> {
    this.state.pending = await this.db.outbox.count()
  }

  private async runOnce(): Promise<void> {
    this.state.syncing = true
    const errors: string[] = []
    try {
      await this.pushAll()
    } catch (e) {
      errors.push(message(e))
    }
    try {
      await this.pullAll()
    } catch (e) {
      errors.push(message(e))
    }
    await this.refreshPending()
    this.state.lastError = errors.length ? errors[0] : null
    if (!errors.length) this.state.lastSyncAt = new Date().toISOString()
    this.state.syncing = false
  }

  private async pushAll(): Promise<void> {
    for (;;) {
      const batch = await this.db.outbox.orderBy('seq').limit(PUSH_BATCH).toArray()
      if (!batch.length) return
      const results = await this.api.push(batch.map((e) => e.op))
      const byOpId = new Map(results.map((r) => [r.op_id, r]))
      await this.db.transaction('rw', this.db.tasks, this.db.outbox, async () => {
        for (const entry of batch) {
          const result = byOpId.get(entry.op.op_id)
          if (!result) continue
          const current = await this.db.outbox.get(entry.task_id)
          // The task was edited again while this op was in flight: keep the newer edit.
          if (current?.op.op_id !== entry.op.op_id) continue
          await this.db.outbox.delete(entry.task_id)
          await this.applyResult(entry.task_id, result)
        }
      })
      if (batch.length < PUSH_BATCH) return
    }
  }

  private async applyResult(taskId: string, result: OpResult): Promise<void> {
    if (result.task) {
      await this.store(result.task)
    } else if (result.status === 'rejected') {
      // not_found (no longer visible) or an invalid new task: drop it.
      await this.db.tasks.delete(taskId)
    }
  }

  private async store(task: Task): Promise<void> {
    if (task.deleted_at) await this.db.tasks.delete(task.id)
    else await this.db.tasks.put(task)
  }

  private async pullAll(): Promise<void> {
    let cursor = await this.db.getCursor()
    for (;;) {
      const page = await this.api.pull(cursor)
      await this.db.transaction('rw', [this.db.tasks, this.db.outbox, this.db.meta], async () => {
        for (const task of page.tasks) {
          if (await this.db.outbox.get(task.id)) continue // local change pending
          await this.store(task)
        }
        for (const id of page.removed) {
          if (await this.db.outbox.get(id)) continue
          await this.db.tasks.delete(id)
        }
        cursor = Math.max(cursor, page.cursor)
        await this.db.setCursor(cursor)
      })
      if (!page.more) return
    }
  }
}
