# Stepwise JSON Schema & CLI Reference

## Guide Object

| Field | Type | Required | Notes |
| --- | --- | --- | --- |
| `id` | `string` | No | Auto-slugified from `title` if omitted |
| `title` | `string` | Yes | Short guide title shown in TUI header |
| `summary` | `string` | No | Optional one-line context |
| `cwd` | `string` | No | Auto-populated by `stepwise load` (used as working directory for `run`/`verify`) |
| `steps` | `Step[]` | Yes | Ordered list of steps |
| `revision` | `u64` | Auto | Incremented on every save |
| `updated_at` | `string` | Auto | UTC ISO-8601 timestamp |
| `handoff` | `HandoffEvent` | Auto | Written when user presses `S`, `m`, completes all steps, or blocks |

## Step Object

| Field | Type | Required | Notes |
| --- | --- | --- | --- |
| `id` | `string` | No | Auto-assigned `step-1`, `step-2`, ... if omitted |
| `title` | `string` | Yes | Concise imperative title (<= 7 words) |
| `action` | `string` | No | 1-2 short sentences of exact action |
| `urls` | `UrlItem[]` | No | Accepts `"https://..."` strings OR `{ "label"?: string, "url": string }` |
| `path` | `string[] \| string` | No | Accepts `["A", "B", "C"]` OR `"A > B > C"` / `"A › B › C"` / `"A -> B -> C"` |
| `fields` | `FieldItem[]` | No | `[{ "label": "Callback URL", "value": "http://..." }]` |
| `items` | `CopyItem[]` | No | `[{ "kind": "command\|query\|code\|text\|env", "label"?: string, "content": string }]` |
| `inputs` | `InputField[]` | No | `[{ "key": string, "label"?: string, "placeholder"?: string, "value"?: string, "secret"?: bool }]` |
| `verify` | `string` | No | Shell command run via `v` / `[v ▶ Verify]`; exit 0 marks step done and saves `last_output` |
| `expect` | `string` | No | Concrete observable check confirming step succeeded |
| `caution` | `string` | No | Amber warning box for non-obvious pitfalls |
| `status` | `string` | No | `pending` (default) \| `active` \| `done` \| `skipped` \| `blocked` |
| `note` | `string` | No | User note/question written from TUI |
| `agent_note` | `string` | No | Agent reply shown with `◆ Agent:` badge in TUI |
| `last_output` | `CommandResult` | Auto | Last inline command/verify execution (`command`, `exit_code`, `stdout`, `stderr`, `duration_ms`, `ran_at`) |

## `handoff` Object (written by TUI)

```json
{
  "sequence": 1,
  "reason": "completed | ping | blocked",
  "step_id": "paste-creds",
  "message": "Progress 2/3 sent from TUI",
  "timestamp": "2026-12-15T23:30:00Z"
}
```

## CLI Reference

`<STEP>` accepts either a 1-based step index (`1`, `2`, ...) or the step `id`.

- `stepwise [ui] [--id <id>] [--theme auto|tokyo|catppuccin|rose|nord|mono|ansi]` — Launch interactive TUI
- `stepwise load [FILE] [--id <id>] [--open] [--pane right|bottom|popup] [--no-focus] [--json]` — Load guide from file or stdin
- `stepwise open [--id <id>] [--pane right|bottom|popup] [--no-focus] [--json]` — Open or reload TUI in multiplexer split
- `stepwise status [--id <id>] [--json] [--redact-secrets]` — Read progress, inputs, command outputs, and user notes
- `stepwise wait [--id <id>] [--timeout 110] [--on-change] [--json] [--redact-secrets]` — Block until handoff (`S`/`m`), completion, or blocker (`exit 0` on event, `exit 124` on timeout)
- `stepwise step-done <STEP> [--id <id>] [--json]` — Mark step done
- `stepwise step-status <STEP> <pending|active|done|skipped|blocked> [--id <id>] [--json]` — Set explicit step status
- `stepwise reply <STEP> <MESSAGE> [--id <id>] [--json]` — Post agent reply visible immediately in TUI
- `stepwise add-step [FILE] [--after <STEP>] [--id <id>] [--json]` — Insert a new step
- `stepwise update-step <STEP> [FILE] [--id <id>] [--json]` — Patch fields on an existing step
- `stepwise list [--json]` — List all saved guides
- `stepwise demo [--open] [--pane right|bottom|popup] [--no-focus]` — Load interactive demo guide
- `stepwise clear [--id <id> | --all]` — Delete one or all guides
- `stepwise update [--check] [--version <tag>] [--from-source] [--skill-only] [--project] [--all-agents] [--force] [--json]` — Self-update binary (SHA-256 verified) and refresh installed Claude skill
- `stepwise uninstall [--yes] [--keep-data] [--project] [--dry-run] [--json]` — Cleanly uninstall binary, Claude skill, and state data
- `stepwise doctor [--json]` — Diagnose binary, PATH, skill installation, clipboard, browser opener, and multiplexer
