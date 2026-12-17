---
name: stepwise
description: Deliver ultra-concise, zero-guesswork step-by-step instructions (exact URLs, UI paths, queries, commands, form values, automated verify checks, and capture fields) in the interactive `stepwise` Rust TUI, with live bidirectional agent-user sync. Use when the user needs manual walkthroughs (cloud consoles, OAuth/API keys, DNS, dashboards, checklists, debugging runbooks) or invokes /stepwise.
allowed-tools: Bash(stepwise:*)
---

# Stepwise — Interactive Zero-Guesswork Instructions

Use `stepwise` whenever the user needs to perform manual steps (dashboards, OAuth apps, API keys, DNS records, SQL queries, console clicks, or multi-step checklists) so they get exact, copy-ready instructions in a tactile hardware-deck TUI with a recessed OLED Co-Pilot instead of scrolling past long chat prose.

## 1. Preflight

Check if `stepwise` is installed:

```bash
command -v stepwise >/dev/null 2>&1
```

If missing, ask the user to install it with:

```bash
curl -fsSL https://raw.githubusercontent.com/yoyocharlie/stepwise/main/install.sh | bash
```

## 2. Zero-Guesswork Authoring Rules

Before writing a single step:
1. **Inspect the workspace first** (`package.json`, `.env*`, ports, domains, project names, database URLs, configs). Never emit placeholders like `<YOUR_DOMAIN>` or `<PORT>` when the real value can be read or inferred from the repo.
2. **Exact URLs**: Always give deep links (`https://github.com/settings/applications/new`), never "go to GitHub settings".
3. **Exact UI breadcrumbs**: Put click sequences in `path` (e.g., `["APIs & Services", "Credentials", "+ Create credentials"]`).
4. **One atomic action per step**:
   - `title`: max 7 words, imperative.
   - `short`: optional 1–2 word channel name engraved on the patchbay strip (e.g. `OAUTH APP`, `KEY PATCH`); defaults to the title.
   - `action`: max 2 short sentences — what to do right now, no fluff or raw backticks.
   - `fields`: exact form label + exact verbatim value to paste. Rendered as 2-column press-to-latch copy pads (`1`–`9` or click).
   - `items`: exact runnable commands, SQL/GraphQL queries, env lines, or snippets (`kind`: `command` | `query` | `code` | `env` | `text`). Users can run `command` blocks asynchronously inside the TUI with `x` (or click `▶ RUN`, cancel with `Esc` / `Ctrl+x`); clicking the code well itself safely copies without executing.
   - `verify`: optional single-line shell command that exits `0` when the step succeeded (e.g. `curl -sf http://localhost:3000/api/health`). Pressing `v` runs it asynchronously, renders output inline, and marks the step done on exit `0`. Any non-zero exit lights the channel's blinking **Fault LED** (it stays lit until the verify passes) and logs a fault card in the OLED — pressing `f` (`[F] AUTO-PATCH`) sends a `blocked` handoff with exit code and stderr straight back to you.
   - `expect`: concrete observable verification ("Shows Client ID and Generate secret button").
   - `caution`: only for non-obvious footguns (trailing slashes, wrong region, irreversible deletes).
5. **Capture values back**: Whenever you need values from the user (API keys, Client IDs, DNS tokens, IDs), add `inputs` (set `"secret": true` for passwords/tokens/secrets). Set `target` to the file you will write them to (e.g. `.env.local`) so the deck shows `[S] STAGE .env.local TO OLED`. Pressing `S` displays a masked `CONFIRM WRITE TO …` preview inside the OLED before sending values back; once committed, write the file yourself and run `stepwise step-done <step>`.

## 3. Load & Open the TUI

Pipe compact JSON into `stepwise load --open --json`:

```bash
stepwise load --open --json <<'EOF'
{
  "title": "Configure GitHub OAuth",
  "summary": "Exact local OAuth settings on port 3000 with live schema check.",
  "steps": [
    {
      "id": "create-app",
      "short": "OAUTH APP",
      "title": "Register OAuth App",
      "action": "Open the exact form below and paste each field.",
      "urls": [{ "label": "GitHub New OAuth App", "url": "https://github.com/settings/applications/new" }],
      "path": ["Settings", "Developer settings", "OAuth Apps", "New OAuth App"],
      "fields": [
        { "label": "Homepage URL", "value": "http://localhost:3000" },
        { "label": "Callback URL", "value": "http://localhost:3000/api/auth/callback/github" }
      ],
      "expect": "Client ID page appears."
    },
    {
      "id": "paste-creds",
      "short": "KEY PATCH",
      "title": "Paste Client ID & Secret",
      "action": "Generate a client secret, then press i to enter both values.",
      "target": ".env.local",
      "inputs": [
        { "key": "github_client_id", "label": "Client ID", "secret": false },
        { "key": "github_client_secret", "label": "Client Secret", "secret": true }
      ],
      "expect": "Both slots show ● STORED."
    },
    {
      "id": "verify-endpoint",
      "short": "LIVE AUTH",
      "title": "Verify OAuth callback route",
      "items": [
        { "kind": "command", "label": "Check auth route", "content": "curl -sI http://localhost:3000/api/auth/providers | head -n 1" }
      ],
      "verify": "curl -sf http://localhost:3000/api/auth/providers | grep -q github",
      "expect": "HTTP 200 and github provider listed."
    }
  ]
}
EOF
```

Check the `"opened"` field in the JSON output:
- **`"reloaded_existing"` or `"tmux"` / `"zellij"` / `"wezterm"` / `"kitty"`**: Reply in 2–3 short lines telling the user the guide is live in the `stepwise` pane (never repeat the full steps in chat).
- **`"manual"`**: Tell the user in 2–3 lines to run `stepwise` in another terminal pane/tab, then follow the steps there.

Mention essential controls briefly: `j/k` channel, `1-9` pad, `o` open, `y` copy, `x` run, `v` verify, `f` diagnose fault, `i` input, `Space` done, `m` OLED message, `S` send back, `Tab` mode (`DECK`/`CO-OP`/`OLED`).

## 4. Bidirectional Sync & Live OLED Streaming

- **Wait for user input, message, fault diagnosis, or handoff** (when the user wants you to continue right after they finish or paste values):
  ```bash
  stepwise wait --timeout 110 --json
  ```
  Exit `0` returns the updated guide (`status`, `inputs`, `note`, `last_output`, `handoff`, `messages`). Exit `124` means still working — tell the user to take their time and message you when ready.
- **Inspect state on the next turn**:
  ```bash
  stepwise status --json
  ```
  Inspect `steps[].last_output` for stdout/stderr/exit code of any command or verify check, and `messages[]` for the recent OLED conversation log (pass `--redact-secrets` whenever sharing or summarizing output).
- **Stream live replies & updates straight into the TUI's recessed OLED log**:
  Every CLI mutation automatically appends a structured `OledMessage` to `guide.messages` (capped at 200) that appears live inside the user's OLED window without interrupting their draft:
  - Reply directly to a question, blocker, or fault:
    ```bash
    stepwise reply <step-number-or-id> "Run npx prisma migrate dev first, then press v to re-verify."
    ```
  - Patch a step live (e.g. inject a fix command or rewire ports):
    ```bash
    stepwise update-step <step> <<'EOF'
    { "verify": "curl -sf http://localhost:3001/api/health" }
    EOF
    ```
  - Insert a step live:
    ```bash
    stepwise add-step --after <step> <<'EOF'
    { "id": "apply-migration", "title": "Apply DB migration", "items": [{ "kind": "command", "label": "Run migration", "content": "npx prisma migrate dev" }] }
    EOF
    ```
  - Mark an automated step done yourself:
    ```bash
    stepwise step-done <step>
    ```

See [the JSON schema reference](references/schema.md) for all fields and CLI commands.
