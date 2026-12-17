# Stepwise JSON Schema & CLI Reference

## Guide Object

| Field | Type | Required | Notes |
| --- | --- | --- | --- |
| `id` | `string` | No | Auto-slugified from `title` if omitted |
| `title` | `string` | Yes | Short guide title shown in TUI top faceplate |
| `summary` | `string` | No | Optional one-line context surfaced in OLED and Guide Picker |
| `cwd` | `string` | No | Auto-populated by `stepwise load` (used as working directory for `run`/`verify` and shown shortened in OLED header) |
| `steps` | `Step[]` | Yes | Ordered list of steps (channels) |
| `revision` | `u64` | Auto | Incremented on every save |
| `updated_at` | `string` | Auto | UTC ISO-8601 timestamp |
| `handoff` | `HandoffEvent` | Auto | Written when user presses `S`, `m`, `f`, completes all steps, or blocks (`b`) |
| `messages` | `OledMessage[]` | Auto | Optional recessed OLED conversation/event log (`sys`, `claude`, `user`, `fault`), omitted when empty and capped at 200 entries |

## Step Object

| Field | Type | Required | Notes |
| --- | --- | --- | --- |
| `id` | `string` | No | Auto-assigned `step-1`, `step-2`, ... if omitted |
| `title` | `string` | Yes | Concise imperative title (<= 7 words) |
| `short` | `string` | No | 1–2 word channel name engraved on the patchbay strip (e.g. `"OAUTH APP"`); defaults to `title` |
| `action` | `string` | No | 1–2 short sentences of exact action |
| `urls` | `UrlItem[]` | No | Accepts `"https://..."` strings OR `{ "label"?: string, "url": string }` |
| `path` | `string[] \| string` | No | Accepts `["A", "B", "C"]` OR `"A > B > C"` / `"A › B › C"` / `"A -> B -> C"` |
| `fields` | `FieldItem[]` | No | `[{ "label": "Callback URL", "value": "http://..." }]` (2-col press-to-latch copy pads; > 64 chars or multi-line span full width) |
| `items` | `CopyItem[]` | No | `[{ "kind": "command\|query\|code\|text\|env", "label"?: string, "content": string }]` (commands run asynchronously via `x`/`▶ RUN`; clicking code well safely copies) |
| `verify` | `string` | No | Shell command run asynchronously via `v` / `◆ VERIFY [V]`; exit `0` marks step done; non-zero lights the Fault LED (until the verify passes) and enables `f` / `[F] AUTO-PATCH` diagnosis |
| `inputs` | `InputField[]` | No | `[{ "key": string, "label"?: string, "placeholder"?: string, "value"?: string, "secret"?: bool }]` (masked in TUI & `ConfirmHandoff`; redacted with `--redact-secrets`) |
| `target` | `string` | No | File the agent writes this step's `inputs` to (e.g. `".env.local"`); labels the `[S] STAGE … TO OLED` key and the `CONFIRM WRITE TO …` tray |
| `expect` | `string` | No | Concrete observable check confirming step succeeded |
| `caution` | `string` | No | Recessed OLED warning bar for non-obvious pitfalls |
| `status` | `string` | No | `pending` (default) \| `active` \| `done` \| `skipped` \| `blocked` |
| `note` | `string` | No | User note/blocker reason written from TUI (`n` / `b`) |
| `agent_note` | `string` | No | Latest agent reply on the step (also appended to `guide.messages` by `stepwise reply` / `add-step` / `update-step`) |
| `last_output` | `CommandResult` | Auto | Last inline command/verify execution (`command`, `exit_code`, `stdout`, `stderr`, `duration_ms`, `ran_at`) |

## `messages` Entry (`OledMessage`, max 200)

```json
{
  "id": 1,
  "role": "sys | claude | user | fault",
  "step_id": "verify-db-schema",
  "text": "Run npx prisma migrate dev first, then press v to re-verify.",
  "timestamp": "2026-12-16T23:00:00Z"
}
```

- Populated automatically by `stepwise reply`, `add-step`, `update-step`, `step-done`, `step-status`, and in-TUI events (verify pass/fault, OLED composer `m`, fault diagnosis `f`, handoff `S`, blocker `b`).
- Legacy guide JSON files without `messages` remain 100% compatible and hydrate cleanly in the TUI without mutating disk.
- `--redact-secrets` scrubs secret input values (>= 4 chars) from `steps[].inputs`, `messages[].text`, and `handoff.message`.

## `handoff` Object (written by TUI)

```json
{
  "sequence": 1,
  "reason": "completed | ping | blocked",
  "step_id": "paste-creds",
  "message": "Progress 2/3 with 2 input(s) sent from TUI",
  "timestamp": "2026-12-16T23:30:00Z"
}
```

## CLI Reference

`<STEP>` accepts either a 1-based step index (`1`, `2`, ...) or the step `id`.

- `stepwise [ui] [--id <id>] [--theme auto|chalk|carbon|phosphor|ansi]` — Launch interactive TUI (legacy theme aliases `tokyo`, `catppuccin`, `rose`, `nord`, `mono`, `16` are also accepted)
- `stepwise load [FILE] [--id <id>] [--open] [--pane right|bottom|popup] [--no-focus] [--json]` — Load guide from file or stdin
- `stepwise open [--id <id>] [--pane right|bottom|popup] [--no-focus] [--json]` — Open or reload TUI in multiplexer split
- `stepwise status [--id <id>] [--json] [--redact-secrets]` — Read progress, inputs, command outputs, notes, and recent OLED messages
- `stepwise wait [--id <id>] [--timeout 110] [--on-change] [--json] [--redact-secrets]` — Block until handoff (`S`/`m`/`f`), completion, or blocker (`b`), returning updated guide JSON/Markdown (`exit 0` on event, `exit 124` on timeout)
- `stepwise step-done <STEP> [--id <id>] [--json]` — Mark step done and log OLED status entry
- `stepwise step-status <STEP> <pending|active|done|skipped|blocked> [--id <id>] [--json]` — Set explicit step status and log OLED status entry
- `stepwise reply <STEP> <MESSAGE> [--id <id>] [--json]` — Post agent reply visible live in the OLED stream and step `agent_note`
- `stepwise add-step [FILE] [--after <STEP>] [--id <id>] [--json]` — Insert a new step and log OLED entry
- `stepwise update-step <STEP> [FILE] [--id <id>] [--json]` — Patch fields on an existing step and log OLED summary
- `stepwise list [--json]` — List all saved guides
- `stepwise demo [--open] [--pane right|bottom|popup] [--no-focus]` — Load interactive 4-step demo guide
- `stepwise clear [--id <id> | --all]` — Delete one or all guides
- `stepwise update [--check] [--version <tag>] [--from-source] [--skill-only] [--project] [--all-agents] [--force] [--json]` — Self-update binary (SHA-256 verified) and refresh installed Claude skill
- `stepwise uninstall [--yes] [--keep-data] [--project] [--dry-run] [--json]` — Cleanly uninstall binary, Claude skill, and state data
- `stepwise doctor [--json]` — Diagnose binary, PATH, skill installation, clipboard, browser opener, multiplexer, and resolved faceplate theme
