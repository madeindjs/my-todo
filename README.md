# my-todo

A small todo list for a family and their AI agents.

- **One binary** (~6 MB, ~10 MB RAM): the web app, a REST API and an MCP server, backed by **SQLite**.
- **todo.txt syntax**: `(A) Buy milk +Groceries @shop due:2026-12-01 t:2026-11-30`
  - `+project`, `@context`, `(A)`–`(Z)` priority
  - `due:YYYY-MM-DD` due date, `t:YYYY-MM-DD` start date (the task stays out of *Today* until then)
- **Description**: a task can carry longer notes in **Markdown** (links, lists, `- [ ]` checklists, tables). They are kept outside the todo.txt line, so editing the line never touches them, and the text search looks in both.
- **Private or shared**: every task is shared with the household, unless it has the **`@private`** context. Private tasks are only visible to their owner, and only the owner can make a task private or shared again.
- **Installable, offline-first web app**: changes are saved on the device and synced when the connection comes back. On conflict, the most recent edit of a task wins.
- **History**: every change records who made it, when, and through which channel: `web` (the app), `api` (REST with a token) or `mcp` (an agent).
- **Agents act as you**: create a personal token in *Settings → Connect an agent* and give it to your MCP client.

<img width="901" height="725" alt="image" src="https://github.com/user-attachments/assets/1a34763c-6f69-4a54-88af-ec27ed97840d" />

<img width="904" height="977" alt="image" src="https://github.com/user-attachments/assets/0260ec70-8198-43c7-9487-ef03e2cae62d" />



## Quick start

```sh
# Download a binary from the GitHub release (or the CI artifacts), then:
my-todo user add alice --display-name "Alice"   # prompts for a password
my-todo serve                                   # http://127.0.0.1:8080
```

Accounts are created **only from the command line**. There is no sign-up page.

| Command | |
|---|---|
| `my-todo serve` | Run the server |
| `my-todo user add <name> [--display-name ..] [--password-stdin]` | Create an account |
| `my-todo user list` | List accounts |
| `my-todo user passwd <name>` | Reset a password (also signs the user out) |
| `my-todo user disable <name>` / `enable <name>` | Disable an account (its history is kept) |
| `my-todo token create <name> --name "claude laptop"` | Create an API/MCP token (printed once) |
| `my-todo token list <name>` / `token revoke <id>` | Manage tokens |
| `my-todo backup <file>` | Consistent copy of the database, safe while serving |

Every command takes `--db <path>` (or `MY_TODO_DB`, default `./my-todo.db`).

### Server options

| Variable | Flag | Default | |
|---|---|---|---|
| `MY_TODO_DB` | `--db` | `my-todo.db` | SQLite file |
| `MY_TODO_LISTEN` | `--listen` | `127.0.0.1:8080` | Listen address |
| `MY_TODO_SECURE_COOKIES` | `--secure-cookies` | `false` | Set to `true` behind HTTPS |
| `MY_TODO_PUBLIC_HOST` | `--public-host` | – | Public host name(s), comma separated. **Required for `/mcp` behind a reverse proxy** (the MCP endpoint rejects unknown `Host` headers) |

## Deployment

The PWA (install, offline) needs **HTTPS**, except on `localhost`. Put the server behind a TLS proxy such as Caddy or Tailscale:

- [`deploy/my-todo.service`](deploy/my-todo.service): systemd unit with sandboxing
- [`deploy/Caddyfile.example`](deploy/Caddyfile.example): Caddy reverse proxy
- [`Dockerfile`](Dockerfile): optional image. Create users with `docker exec -it <container> /my-todo user add alice`

Back up with `my-todo backup /path/to/backup.db` (for example from a daily timer).

## Connecting an agent (MCP)

1. In the web app, open **Settings → Connect an agent**, name the token, and copy it (it is shown once). You can also run `my-todo token create alice --name agent`.
2. Add the server to your MCP client (Streamable HTTP):

   ```sh
   claude mcp add --transport http my-todo https://todo.example.com/mcp \
     --header "Authorization: Bearer mtd_…"
   ```

Tools: `list_tasks`, `get_task`, `add_task`, `update_task`, `complete_task`, `delete_task`, `list_projects`, `list_contexts`, `get_task_history`.

The agent sees and edits exactly what its user can. Its changes appear in the history with an **MCP** badge. Revoke the token in Settings at any time.

## REST API

Authenticate with the session cookie (web app) or `Authorization: Bearer <token>`.

| | |
|---|---|
| `GET /api/tasks?project=&context=&done=&due_before=&due_after=&available_on=&query=` | List visible tasks |
| `POST /api/tasks` `{"text": "Buy milk +Groceries", "description": "Oat, **not** soy"}` (or structured fields) | Create |
| `GET / PATCH / DELETE /api/tasks/{id}` | Read, update (`text` or fields; `null` clears, `"description": ""` clears the notes), delete (soft) |
| `POST /api/tasks/{id}/complete` `{"done": true}` · `POST /api/tasks/{id}/restore` | Complete or reopen, restore |
| `GET /api/tasks/{id}/history` | Change history |
| `GET /api/projects` · `GET /api/contexts` | Tags with counts |
| `GET /api/export.txt` | Everything as a todo.txt file |
| `POST /api/sync/push` · `GET /api/sync/pull?since=` | Offline sync protocol (used by the web app) |
| `GET/POST /api/me/tokens`, `DELETE /api/me/tokens/{id}`, `PUT /api/me/password` | Session only: tokens cannot manage tokens |

## Development

Requirements: Rust (stable), Node 24.

```sh
cd web && npm ci && npm run build && cd ..   # the server embeds web/dist
cargo run -- user add alice
cargo run -- serve                           # API on :8080
cd web && npm run dev                        # Vite on :5173, proxies /api and /mcp
```

Tests: `cd web && npm test` and `cargo test`. With [`just`](https://just.systems): `just test`, `just lint`, `just build`.

Layout:

- `src/`: Axum server
  - `service/`: tasks, history, sync, users, tokens
  - `api/`: REST
  - `mcp.rs`
  - `todotxt.rs`
- `migrations/`: SQLite schema
- `web/`: Vue 3, Tailwind and PWA app
  - `src/sync/`: offline sync engine
  - `src/tasks/`: local mutations and lists
- `tests/fixtures/todotxt_cases.json`: parser cases shared by the Rust and TypeScript test suites

CI (`.github/workflows/ci.yml`) builds and tests everything. It uploads static `x86_64` and `aarch64` Linux binaries as workflow artifacts, and attaches them to a GitHub release when a `v*` tag is pushed.
