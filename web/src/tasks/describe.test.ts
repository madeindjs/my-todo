import { describe, expect, it } from 'vitest'
import type { TaskEvent } from '../types'
import { describeEvent, relativeTime } from './describe'

const ev = (kind: string, changes: Record<string, unknown> = {}): TaskEvent => ({
  id: 'E', task_id: 'T', actor_id: 'U', actor_name: 'Alice', via: 'mcp', kind, changes,
  occurred_at: '2026-11-28T10:00:00.000Z', recorded_at: '2026-11-28T10:00:00.000Z',
})

describe('describeEvent', () => {
  it('describes each event kind', () => {
    expect(describeEvent(ev('renamed', { title: ['milk', 'Buy milk'] }))).toBe('Renamed “milk” → “Buy milk”')
    expect(describeEvent(ev('dates_changed', { due_date: [null, '2026-12-01'] }))).toBe('Due — → 2026-12-01')
    expect(describeEvent(ev('tags_changed', { projects: [[], ['Home']] }))).toBe('Projects — → Home')
    expect(describeEvent(ev('privacy_changed', { is_private: [false, true] }))).toBe('Made private')
    expect(describeEvent(ev('completed'))).toBe('Completed')
    expect(describeEvent(ev('description_changed', { description: ['', 'notes'] }))).toBe('Added a description')
    expect(describeEvent(ev('description_changed', { description: ['a', 'b'] }))).toBe('Edited the description')
    expect(describeEvent(ev('description_changed', { description: ['a', ''] }))).toBe('Removed the description')
  })
  it('formats relative times', () => {
    const now = Date.parse('2026-11-28T12:00:00.000Z')
    expect(relativeTime('2026-11-28T11:59:30.000Z', now)).toBe('just now')
    expect(relativeTime('2026-11-28T10:00:00.000Z', now)).toBe('2 h ago')
  })
})
