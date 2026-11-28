<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ApiError, api } from '../api/client'
import { relativeTime } from '../tasks/describe'
import { useAuth } from '../stores/auth'
import type { ApiToken } from '../types'

const auth = useAuth()
const router = useRouter()

const tokens = ref<ApiToken[]>([])
const tokenError = ref('')
const newTokenName = ref('')
const created = ref<{ name: string; secret: string } | null>(null)
const copied = ref(false)

const mcpUrl = `${location.origin}/mcp`
const snippet = computed(() =>
  created.value
    ? `claude mcp add --transport http my-todo ${mcpUrl} --header "Authorization: Bearer ${created.value.secret}"`
    : '',
)

async function loadTokens() {
  try {
    tokens.value = await api.tokens()
    tokenError.value = ''
  } catch (e) {
    tokenError.value = e instanceof ApiError ? e.message : 'Token management needs a connection.'
  }
}
onMounted(loadTokens)

async function createToken() {
  const name = newTokenName.value.trim()
  if (!name) return
  try {
    const res = await api.createToken(name)
    created.value = { name: res.token.name, secret: res.secret }
    copied.value = false
    newTokenName.value = ''
    await loadTokens()
  } catch (e) {
    tokenError.value = e instanceof Error ? e.message : String(e)
  }
}

async function revoke(t: ApiToken) {
  if (!confirm(`Revoke "${t.name}"? The agent using it will lose access.`)) return
  await api.revokeToken(t.id)
  if (created.value?.name === t.name) created.value = null
  await loadTokens()
}

async function copy(s: string) {
  await navigator.clipboard.writeText(s)
  copied.value = true
}

const currentPassword = ref('')
const newPassword = ref('')
const passwordMsg = ref('')
async function changePassword() {
  passwordMsg.value = ''
  try {
    await api.changePassword(currentPassword.value, newPassword.value)
    currentPassword.value = newPassword.value = ''
    passwordMsg.value = 'Password changed.'
  } catch (e) {
    passwordMsg.value = e instanceof Error ? e.message : String(e)
  }
}

async function logout() {
  await auth.logout()
  await router.replace('/login')
}
</script>

<template>
  <main class="mx-auto max-w-2xl space-y-8 px-4 pb-16 pt-3">
    <header class="flex items-center justify-between">
      <h1 class="text-xl font-semibold">Settings</h1>
      <RouterLink to="/" class="btn">Back</RouterLink>
    </header>

    <p class="text-sm text-gray-600 dark:text-gray-400">
      Signed in as <strong>{{ auth.me?.display_name }}</strong> ({{ auth.me?.username }})
    </p>

    <section class="space-y-3">
      <h2 class="font-medium">Connect an agent</h2>
      <p class="text-sm text-gray-600 dark:text-gray-400">
        A token lets an AI agent use your tasks over MCP (or scripts over the REST API). It acts as you, and its changes
        show up in the history as "MCP".
      </p>
      <form class="flex gap-2" @submit.prevent="createToken">
        <input v-model="newTokenName" class="input" placeholder="Token name, e.g. claude laptop" maxlength="64" />
        <button type="submit" class="btn-primary shrink-0">Create token</button>
      </form>
      <div v-if="created" class="space-y-2 rounded-md border border-amber-300 bg-amber-50 p-3 text-sm dark:border-amber-700 dark:bg-amber-950">
        <p>Copy it now: <strong>it will not be shown again</strong>.</p>
        <code class="block break-all rounded bg-white p-2 font-mono text-xs dark:bg-gray-900">{{ created.secret }}</code>
        <p>Claude Code:</p>
        <code class="block break-all rounded bg-white p-2 font-mono text-xs dark:bg-gray-900">{{ snippet }}</code>
        <p class="text-xs text-gray-600 dark:text-gray-400">Other MCP clients: Streamable HTTP at <code>{{ mcpUrl }}</code> with the header <code>Authorization: Bearer &lt;token&gt;</code>.</p>
        <button type="button" class="btn" @click="copy(snippet)">{{ copied ? 'Copied' : 'Copy command' }}</button>
      </div>
      <p v-if="tokenError" class="text-sm text-red-600">{{ tokenError }}</p>
      <ul class="divide-y divide-gray-100 text-sm dark:divide-gray-800">
        <li v-for="t in tokens" :key="t.id" class="flex items-center justify-between py-2">
          <span>
            {{ t.name }}
            <span class="block text-xs text-gray-500">
              created {{ relativeTime(t.created_at) }} · {{ t.last_used_at ? `last used ${relativeTime(t.last_used_at)}` : 'never used' }}
            </span>
          </span>
          <button type="button" class="btn text-red-600" @click="revoke(t)">Revoke</button>
        </li>
      </ul>
    </section>

    <section class="space-y-3">
      <h2 class="font-medium">Change password</h2>
      <form class="space-y-2" @submit.prevent="changePassword">
        <input v-model="currentPassword" type="password" autocomplete="current-password" placeholder="Current password" class="input" required />
        <input v-model="newPassword" type="password" autocomplete="new-password" placeholder="New password (8+ characters)" minlength="8" class="input" required />
        <button type="submit" class="btn-primary">Change password</button>
        <p v-if="passwordMsg" class="text-sm">{{ passwordMsg }}</p>
      </form>
    </section>

    <section class="flex flex-wrap gap-2">
      <a href="/api/export.txt" class="btn" download="todo.txt">Export as todo.txt</a>
      <button type="button" class="btn text-red-600" @click="logout">Sign out</button>
    </section>
  </main>
</template>
