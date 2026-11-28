import type { ApiToken, Op, OpResult, PullPage, TaskEvent, User, Via } from '../types'

export class ApiError extends Error {
  readonly status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

/** Called when the server says the session is gone (local data is kept). */
let onUnauthorized: () => void = () => {}
export function setUnauthorizedHandler(fn: () => void) {
  onUnauthorized = fn
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(path, {
    method,
    credentials: 'same-origin',
    headers: body === undefined ? {} : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  if (res.status === 401 && path !== '/api/auth/login') onUnauthorized()
  if (!res.ok) {
    let message = res.statusText
    try {
      message = ((await res.json()) as { error?: string }).error ?? message
    } catch {
      /* not JSON */
    }
    throw new ApiError(res.status, message)
  }
  if (res.status === 204) return undefined as T
  return (await res.json()) as T
}

export const api = {
  me: () => request<{ user: User; via: Via }>('GET', '/api/me'),
  login: (username: string, password: string) =>
    request<{ user: User }>('POST', '/api/auth/login', { username, password }),
  logout: () => request<void>('POST', '/api/auth/logout'),
  changePassword: (current_password: string, new_password: string) =>
    request<void>('PUT', '/api/me/password', { current_password, new_password }),

  tokens: () => request<ApiToken[]>('GET', '/api/me/tokens'),
  createToken: (name: string) => request<{ token: ApiToken; secret: string }>('POST', '/api/me/tokens', { name }),
  revokeToken: (id: string) => request<void>('DELETE', `/api/me/tokens/${encodeURIComponent(id)}`),

  history: (taskId: string) => request<TaskEvent[]>('GET', `/api/tasks/${encodeURIComponent(taskId)}/history`),
  restore: (taskId: string) => request<unknown>('POST', `/api/tasks/${encodeURIComponent(taskId)}/restore`),

  push: async (ops: Op[]) => (await request<{ results: OpResult[] }>('POST', '/api/sync/push', { ops })).results,
  pull: (since: number) => request<PullPage>('GET', `/api/sync/pull?since=${since}`),
}
