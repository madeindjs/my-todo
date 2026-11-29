import { describe, expect, it } from 'vitest'
import type { Task } from '../types'
import { filterTasks, sortTasks, tagCounts, dueStatus } from './lists'

let n = 0
function task(over: Partial<Task>): Task {
  n++
  return {
    id: `T${n}`, owner_id: 'U1', title: `t${n}`, description: '', priority: null, done: false, completed_at: null,
    created_at: `2026-11-0${n % 9 + 1}T00:00:00.000Z`, start_date: null, due_date: null, projects: [], contexts: [],
    extra: {}, is_private: false, updated_at: '2026-11-01T00:00:00.000Z', rev: 1, deleted_at: null, text: '', ...over,
  }
}

const today = '2026-11-28'
const open = task({ title: 'open' })
const later = task({ title: 'later', start_date: '2026-12-05' })
const started = task({ title: 'started', start_date: '2026-11-28', due_date: '2026-11-30' })
const done = task({ title: 'done', done: true, projects: ['Home'] })
const secret = task({ title: 'secret', contexts: ['private'], is_private: true, projects: ['home'] })
const all = [open, later, started, done, secret]
const titles = (ts: Task[]) => ts.map((t) => t.title)

describe('smart lists', () => {
  it('today: open tasks that have started', () => {
    expect(titles(filterTasks(all, { list: 'today' }, today))).toEqual(['started', 'open', 'secret'])
  })
  it('upcoming: open tasks starting later', () => {
    expect(titles(filterTasks(all, { list: 'upcoming' }, today))).toEqual(['later'])
  })
  it('private and done', () => {
    expect(titles(filterTasks(all, { list: 'private' }, today))).toEqual(['secret'])
    expect(titles(filterTasks(all, { list: 'done' }, today))).toEqual(['done'])
  })
  it('project and context filters are case-insensitive and include all open tasks', () => {
    expect(titles(filterTasks(all, { list: 'all', project: 'HOME' }, today))).toEqual(['secret'])
    expect(titles(filterTasks(all, { list: 'done', project: 'home' }, today))).toEqual(['done'])
    expect(titles(filterTasks(all, { list: 'all', context: 'Private' }, today))).toEqual(['secret'])
  })
  it('all: every open task', () => {
    expect(filterTasks(all, { list: 'all' }, today)).toHaveLength(4)
  })
})

describe('sorting and helpers', () => {
  it('sorts by due date, then priority, then creation', () => {
    const a = task({ title: 'a', due_date: '2026-12-01' })
    const b = task({ title: 'b', due_date: '2026-11-29' })
    const c = task({ title: 'c', priority: 'A' })
    const d = task({ title: 'd', priority: 'B' })
    expect(titles(sortTasks([d, a, c, b]))).toEqual(['b', 'a', 'c', 'd'])
  })
  it('counts tags case-insensitively over open tasks', () => {
    expect(tagCounts(all, 'projects')).toEqual([{ name: 'home', count: 1 }])
  })
  it('classifies due dates', () => {
    expect(dueStatus(task({ due_date: '2026-11-27' }), today)).toBe('overdue')
    expect(dueStatus(task({ due_date: '2026-11-28' }), today)).toBe('today')
    expect(dueStatus(task({ due_date: '2026-11-29' }), today)).toBe('later')
    expect(dueStatus(task({ due_date: '2026-11-27', done: true }), today)).toBe(null)
  })
})
