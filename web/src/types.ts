export type Via = 'web' | 'api' | 'mcp'

export interface User {
  id: string
  username: string
  display_name: string
  disabled_at: string | null
  created_at: string
}

export interface Task {
  id: string
  owner_id: string
  title: string
  /** Free-form Markdown notes (not part of the todo.txt line). */
  description: string
  priority: string | null
  done: boolean
  completed_at: string | null
  created_at: string
  start_date: string | null
  due_date: string | null
  projects: string[]
  contexts: string[]
  extra: Record<string, string>
  is_private: boolean
  updated_at: string
  /** Server change counter; 0 for tasks not yet synced. */
  rev: number
  deleted_at: string | null
  text: string
}

export interface TaskEvent {
  id: string
  task_id: string
  actor_id: string
  actor_name: string
  via: Via
  kind: string
  changes: Record<string, unknown>
  occurred_at: string
  recorded_at: string
}

export interface ApiToken {
  id: string
  user_id: string
  name: string
  last_used_at: string | null
  created_at: string
}

/** Full client-side task state sent on upsert. */
export interface SyncTask {
  id: string
  title: string
  description: string
  priority: string | null
  done: boolean
  completed_at: string | null
  created_at: string
  start_date: string | null
  due_date: string | null
  projects: string[]
  contexts: string[]
  extra: Record<string, string>
}

export type Op =
  | { op_id: string; type: 'upsert'; task: SyncTask; updated_at: string }
  | { op_id: string; type: 'delete'; task_id: string; updated_at: string }

export interface OpResult {
  op_id: string
  status: 'applied' | 'rejected'
  reason?: 'stale' | 'forbidden' | 'invalid' | 'not_found'
  message?: string
  task?: Task
}

export interface PullPage {
  tasks: Task[]
  removed: string[]
  cursor: number
  more: boolean
}
