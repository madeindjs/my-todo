// todo.txt parser and serialiser: a port of `src/todotxt.rs`.
// Both are tested against `tests/fixtures/todotxt_cases.json`.

export const PRIVATE_CONTEXT = 'private'

export interface ParsedTask {
  done: boolean
  priority: string | null
  completed_at: string | null
  created_at: string | null
  title: string
  projects: string[]
  contexts: string[]
  due_date: string | null
  start_date: string | null
  extra: Record<string, string>
}

export function isPrivate(contexts: string[]): boolean {
  return contexts.some((c) => c.toLowerCase() === PRIVATE_CONTEXT)
}

/** A real calendar date written as YYYY-MM-DD. */
export function isDate(s: string): boolean {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(s)
  if (!m) return false
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])]
  if (mo < 1 || mo > 12 || d < 1) return false
  const daysInMonth = new Date(Date.UTC(y, mo, 0)).getUTCDate()
  return d <= daysInMonth
}

function priorityToken(s: string): string | null {
  return /^\([A-Z]\)$/.test(s) ? s[1] : null
}

function keyValue(token: string): [string, string] | null {
  const i = token.indexOf(':')
  if (i < 0) return null
  const key = token.slice(0, i)
  const value = token.slice(i + 1)
  if (!/^[A-Za-z][A-Za-z0-9_-]*$/.test(key)) return null
  if (value === '' || value.startsWith('/')) return null
  return [key, value]
}

function pushUnique(list: string[], value: string) {
  const lower = value.toLowerCase()
  if (!list.some((v) => v.toLowerCase() === lower)) list.push(value)
}

export function emptyTask(): ParsedTask {
  return {
    done: false,
    priority: null,
    completed_at: null,
    created_at: null,
    title: '',
    projects: [],
    contexts: [],
    due_date: null,
    start_date: null,
    extra: {},
  }
}

export function parse(line: string): ParsedTask {
  const tokens = line.split(/\s+/).filter((t) => t !== '')
  const task = emptyTask()
  let i = 0

  if (tokens[0] === 'x') {
    task.done = true
    i++
    if (i < tokens.length && isDate(tokens[i])) {
      task.completed_at = tokens[i++]
      if (i < tokens.length && isDate(tokens[i])) task.created_at = tokens[i++]
    }
  } else {
    const p = tokens.length ? priorityToken(tokens[0]) : null
    if (p) {
      task.priority = p
      i++
    }
    if (i < tokens.length && isDate(tokens[i])) task.created_at = tokens[i++]
  }

  const words: string[] = []
  const extra: [string, string][] = []
  for (const token of tokens.slice(i)) {
    if (token.length > 1 && token.startsWith('+')) {
      pushUnique(task.projects, token.slice(1))
      continue
    }
    if (token.length > 1 && token.startsWith('@')) {
      pushUnique(task.contexts, token.slice(1))
      continue
    }
    const kv = keyValue(token)
    if (!kv) {
      words.push(token)
      continue
    }
    const [key, value] = kv
    if (key === 'due' && isDate(value)) task.due_date = value
    else if (key === 't' && isDate(value)) task.start_date = value
    else if (key === 'pri' && task.priority === null && /^[A-Z]$/.test(value)) task.priority = value
    else if (key === 'due' || key === 't' || key === 'pri') words.push(token)
    else extra.push([key, value])
  }
  // Last value wins and keys are sorted, like Rust's BTreeMap.
  const merged = new Map(extra)
  task.extra = Object.fromEntries([...merged].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)))
  task.title = words.join(' ')
  return task
}

export function format(t: ParsedTask): string {
  const parts: string[] = []
  if (t.done) {
    parts.push('x')
    if (t.completed_at) parts.push(t.completed_at)
  } else if (t.priority) {
    parts.push(`(${t.priority})`)
  }
  if (t.created_at) parts.push(t.created_at)
  if (t.title) parts.push(t.title)
  for (const p of t.projects) parts.push(`+${p}`)
  for (const c of t.contexts) parts.push(`@${c}`)
  if (t.due_date) parts.push(`due:${t.due_date}`)
  if (t.start_date) parts.push(`t:${t.start_date}`)
  for (const k of Object.keys(t.extra).sort()) parts.push(`${k}:${t.extra[k]}`)
  if (t.done && t.priority) parts.push(`pri:${t.priority}`)
  return parts.join(' ')
}
