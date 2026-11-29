import 'fake-indexeddb/auto'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { TodoDb } from '../db'
import { createTask, deleteTask, setDone, updateTask } from '../tasks/local'
import type { Op, OpResult, PullPage, Task, User } from '../types'
import { SyncEngine, type SyncApi } from './engine'

const me: User = { id: 'U1', username: 'alice', display_name: 'Alice', disabled_at: null, created_at: '2026-01-01T00:00:00.000Z' }

let db: TodoDb
let n = 0
beforeEach(async () => {
  db = new TodoDb(`test-${n++}`)
  await db.open()
})

function serverVersion(op: Extract<Op, { type: 'upsert' }>, rev: number): Task {
  return {
    ...op.task,
    owner_id: me.id,
    is_private: op.task.contexts.includes('private'),
    updated_at: op.updated_at,
    rev,
    deleted_at: null,
    text: `server ${op.task.title}`,
  }
}

function fakeApi(overrides: Partial<SyncApi> = {}): SyncApi & { pushed: Op[][] } {
  const pushed: Op[][] = []
  return {
    pushed,
    push: vi.fn(async (ops: Op[]) => {
      pushed.push(ops)
      return ops.map((op, i): OpResult =>
        op.type === 'upsert'
          ? { op_id: op.op_id, status: 'applied', task: serverVersion(op, 10 + i) }
          : { op_id: op.op_id, status: 'applied' },
      )
    }),
    pull: vi.fn(async (since: number): Promise<PullPage> => ({ tasks: [], removed: [], cursor: since, more: false })),
    ...overrides,
  }
}

describe('local mutations', () => {
  it('creates a task locally from a todo.txt line and queues an upsert', async () => {
    const t = await createTask(db, me, '(A) Buy milk +Groceries @private due:2026-12-01')
    expect(t.title).toBe('Buy milk')
    expect(t.priority).toBe('A')
    expect(t.is_private).toBe(true)
    expect(t.rev).toBe(0)
    expect(t.owner_id).toBe(me.id)
    expect(t.text).toMatch(/^\(A\) \d{4}-\d{2}-\d{2} Buy milk \+Groceries @private due:2026-12-01$/)
    expect(await db.tasks.get(t.id)).toEqual(t)
    const ops = await db.outbox.toArray()
    expect(ops).toHaveLength(1)
    expect(ops[0].op.type).toBe('upsert')
  })

  it('rejects a line without a title', async () => {
    await expect(createTask(db, me, '+Home @phone')).rejects.toThrow(/title/)
  })

  it('coalesces successive edits of a task into one queued op', async () => {
    const t = await createTask(db, me, 'Buy milk')
    await updateTask(db, t.id, { title: 'Buy oat milk' })
    await setDone(db, t.id, true)
    const ops = await db.outbox.toArray()
    expect(ops).toHaveLength(1)
    const op = ops[0].op
    expect(op.type === 'upsert' && op.task.title).toBe('Buy oat milk')
    expect(op.type === 'upsert' && op.task.done).toBe(true)
    const local = (await db.tasks.get(t.id))!
    expect(local.completed_at).not.toBeNull()
    expect(local.text.startsWith('x ')).toBe(true)
  })

  it('updates from a whole todo.txt line', async () => {
    const t = await createTask(db, me, 'Buy milk')
    const u = await updateTask(db, t.id, { text: 'Buy bread +Groceries t:2026-12-02' })
    expect(u.title).toBe('Buy bread')
    expect(u.projects).toEqual(['Groceries'])
    expect(u.start_date).toBe('2026-12-02')
    expect(u.created_at).toBe(t.created_at)
  })

  it('keeps the Markdown description outside the todo.txt line and syncs it', async () => {
    const t = await createTask(db, me, 'Fix sink', { description: '- washer\r\n- **tap**\n\n' })
    expect(t.description).toBe('- washer\n- **tap**')
    expect(t.text).not.toContain('washer')
    const u = await updateTask(db, t.id, { text: 'Fix the sink +Home' })
    expect(u.description).toBe('- washer\n- **tap**')
    const [entry] = await db.outbox.toArray()
    expect(entry.op.type === 'upsert' && entry.op.task.description).toBe('- washer\n- **tap**')
    await expect(updateTask(db, t.id, { description: 'x'.repeat(20_001) })).rejects.toThrow(/limited/)
  })

  it('deletes locally and queues a delete op replacing pending upserts', async () => {
    const t = await createTask(db, me, 'Buy milk')
    await deleteTask(db, t.id)
    expect(await db.tasks.get(t.id)).toBeUndefined()
    const ops = await db.outbox.toArray()
    expect(ops.map((o) => o.op.type)).toEqual(['delete'])
  })
})

describe('sync engine', () => {
  it('pushes queued ops, stores the server version and clears the outbox', async () => {
    const api = fakeApi()
    const t = await createTask(db, me, 'Buy milk')
    await new SyncEngine(db, api).sync()
    expect(api.pushed).toHaveLength(1)
    expect(await db.outbox.count()).toBe(0)
    const stored = (await db.tasks.get(t.id))!
    expect(stored.rev).toBe(10)
    expect(stored.text).toBe('server Buy milk')
  })

  it('pulls changes since the cursor, applies removals and loops while more', async () => {
    const remote = (id: string, rev: number): Task => ({
      id, owner_id: 'U2', title: id, description: '', priority: null, done: false, completed_at: null,
      created_at: '2026-11-01T00:00:00.000Z', start_date: null, due_date: null, projects: [], contexts: [],
      extra: {}, is_private: false, updated_at: '2026-11-01T00:00:00.000Z', rev, deleted_at: null, text: id,
    })
    await db.tasks.put(remote('GONE', 1))
    const pages: PullPage[] = [
      { tasks: [remote('A', 5)], removed: ['GONE'], cursor: 5, more: true },
      { tasks: [remote('B', 6)], removed: [], cursor: 6, more: false },
    ]
    const pull = vi.fn(async () => pages.shift()!)
    const engine = new SyncEngine(db, fakeApi({ pull }))
    await engine.sync()
    expect(pull).toHaveBeenNthCalledWith(1, 0)
    expect(pull).toHaveBeenNthCalledWith(2, 5)
    expect((await db.tasks.toArray()).map((t) => t.id).sort()).toEqual(['A', 'B'])
    expect(await db.getCursor()).toBe(6)
    expect(engine.state.lastSyncAt).not.toBeNull()
  })

  it('replaces a local edit that lost last-write-wins with the server version', async () => {
    const t = await createTask(db, me, 'Mine')
    const api = fakeApi({
      push: vi.fn(async (ops: Op[]) =>
        ops.map((op): OpResult => ({
          op_id: op.op_id, status: 'rejected', reason: 'stale',
          task: { ...serverVersion(op as Extract<Op, { type: 'upsert' }>, 3), title: 'Theirs' },
        })),
      ),
    })
    await new SyncEngine(db, api).sync()
    expect((await db.tasks.get(t.id))!.title).toBe('Theirs')
    expect(await db.outbox.count()).toBe(0)
  })

  it('drops a task the server says is not visible', async () => {
    const t = await createTask(db, me, 'Ghost')
    const api = fakeApi({
      push: vi.fn(async (ops: Op[]) => ops.map((op): OpResult => ({ op_id: op.op_id, status: 'rejected', reason: 'not_found' }))),
    })
    await new SyncEngine(db, api).sync()
    expect(await db.tasks.get(t.id)).toBeUndefined()
  })

  it('keeps the outbox when offline and reports the error', async () => {
    await createTask(db, me, 'Offline')
    const engine = new SyncEngine(db, fakeApi({ push: vi.fn(async () => { throw new TypeError('Failed to fetch') }) }))
    await engine.sync()
    expect(await db.outbox.count()).toBe(1)
    expect(engine.state.lastError).toMatch(/fetch/)
    expect(engine.state.pending).toBe(1)
  })

  it('does not let a pull overwrite a task with pending local changes', async () => {
    const t = await createTask(db, me, 'Local edit')
    const page: PullPage = {
      tasks: [{ ...(await db.tasks.get(t.id))!, title: 'Server', rev: 9 }],
      removed: [],
      cursor: 9,
      more: false,
    }
    // Push fails (offline) but pull is attempted independently afterwards.
    const engine = new SyncEngine(db, fakeApi({ push: vi.fn(async () => { throw new TypeError('offline') }), pull: vi.fn(async () => page) }))
    await engine.sync()
    expect((await db.tasks.get(t.id))!.title).toBe('Local edit')
  })

  it('keeps an edit made while its previous version was being pushed', async () => {
    const t = await createTask(db, me, 'v1')
    const api = fakeApi()
    const originalPush = api.push
    api.push = vi.fn(async (ops: Op[]) => {
      await updateTask(db, t.id, { title: 'v2' })
      return originalPush(ops)
    })
    await new SyncEngine(db, api).sync()
    const ops = await db.outbox.toArray()
    expect(ops).toHaveLength(1)
    expect(ops[0].op.type === 'upsert' && ops[0].op.task.title).toBe('v2')
    expect((await db.tasks.get(t.id))!.title).toBe('v2')
  })
})
