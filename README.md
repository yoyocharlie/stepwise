# stepwise

**Zero-guesswork, step-by-step instructions from Claude Code — inside a fast, vim- and mouse-friendly Rust TUI.**

Instead of burying exact URLs, SQL queries, callback fields, and API keys inside long scrolling chat walls, `stepwise` teaches Claude to emit crisp, zero-placeholder steps directly into a live interactive terminal pane where you and the agent work side by side.

```text
╭─ ◆ stepwise │ Configure GitHub OAuth for Local App ──── 1/4 ━━░░░░░░░░ 25% ● live ─╮
╭─ Steps ──────────────────╮╭─ Step 1/4 ────────────────────────────────────────────────╮
│ ✓  1. Register OAuth App ││ Register a new GitHub OAuth App                  ✓ DONE   │
│ ▸  2. Paste Credentials ▫││                                                           │
│ ○  3. Verify DB Schema   ││ Open the exact creation page below and fill each field.   │
│ ○  4. Hand off to Claude ││                                                           │
│                          ││ URL                                                       │
│                          ││ [1] ↗ GitHub New OAuth App  https://github.com/… [y Copy] │
│                          ││                                                           │
│                          ││ CLICK PATH                                                │
│                          ││ Settings › Developer settings › OAuth Apps › New OAuth App│
│                          ││                                                           │
│                          ││ EXACT FIELDS                                              │
│                          ││ [2] Callback URL │ http://localhost:3000/api/auth/... [y] │
╰──────────────────────────╯╰───────────────────────────────────────────────────────────╯
 [✓ Done]  [⊘ Skip]  [! Stuck]  [+ Note]  [↗ Send to Agent]  [? Help]
 j/k step · h/l focus · Space done · o open · y copy · 1-9 item · i input · S send · ?
```

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/yoyocharlie/stepwise/main/install.sh | bash
```

Installs:
- The `stepwise` Rust binary to `~/.local/bin/stepwise` (prebuilt release binary on macOS/Linux `arm64`/`x86_64`, with automatic `cargo` fallback)
- The Claude Code skill to `~/.claude/skills/stepwise/`

Options:
- Install into the current project instead (`.claude/skills/stepwise`): `curl -fsSL https://raw.githubusercontent.com/yoyocharlie/stepwise/main/install.sh | bash -s -- --project`
- Also install for Codex / other agents (`~/.agents/skills/stepwise`): add `--all-agents`
- Try the interactive TUI immediately: `stepwise demo && stepwise`

## Uninstall

```bash
curl -fsSL https://raw.githubusercontent.com/yoyocharlie/stepwise/main/uninstall.sh | bash
```

Add `--keep-data` to preserve saved guide state in `~/.local/state/stepwise`.

## Using with Claude Code

Claude automatically activates `/stepwise` when you ask for manual setup, console walkthroughs, OAuth/DNS configuration, or debugging runbooks — or invoke it directly:

```text
/stepwise walk me through setting up GitHub OAuth for this repo
```

1. Claude inspects your local project config for exact ports, URLs, and names (no `<YOUR_DOMAIN>` placeholders).
2. Claude pipes the structured steps into `stepwise load --open`.
   - Inside **tmux**, **Zellij**, **WezTerm**, or **Kitty**, `stepwise` automatically opens or hot-reloads in a split pane.
   - Outside a multiplexer, run `stepwise` in any second terminal tab/pane.
3. Work through each step with keyboard or mouse:
   - Press `o` (or click a URL pill) to open exact deep links in your browser.
   - Press `y` or `1`–`9` (or click `[y Copy]`) to copy exact field values, SQL queries, or shell commands (via native clipboard + OSC 52 over SSH).
   - Press `i` (or click an input box) to paste tokens/IDs back (`secret: true` fields are masked).
   - Press `b` if stuck to attach a blocker note, or `S` (`Shift+S`) to signal Claude (`stepwise wait` wakes immediately; Claude can reply inside the TUI via `stepwise reply`).

## Keyboard & Mouse Reference

| Key / Action | Effect |
| --- | --- |
| `j` / `k` or `↓` / `↑` | Move step (sidebar) or action item (detail pane) |
| `h` / `l` or `←` / `→` / `Tab` | Switch focus between Steps and Detail pane |
| `gg` / `G` | Jump to first / last step or item |
| `J` / `K` or `Ctrl+d` / `Ctrl+u` | Scroll detail card down / up |
| `Space` | Toggle current step Done (`✓`) and jump to next unfinished |
| `s` / `b` / `u` | Toggle Skipped (`⊘`) / Mark Blocked with note (`!`) / Undo |
| `o` | Open focused (or first) URL in browser |
| `y` / `Y` | Copy focused item / Copy entire step as plain text |
| `1`–`9` | Trigger numbered URL, field, command/query block, or input |
| `i` / `n` | Edit input field / Add or edit step note |
| `S` (`Shift+S`) | Send progress, inputs, and notes back to Claude |
| `/` · `p` · `[` / `]` | Filter steps · Open guide picker · Cycle guides |
| `?` / `q` | Toggle help overlay / Quit |
| **Mouse** | Click steps, URLs, `[y Copy]`, input boxes, footer pills; scroll wheel |

## CLI Commands

```text
stepwise [ui] [--id <id>] [--theme auto|ansi]
stepwise load [FILE|-] [--id <id>] [--open] [--pane right|bottom|popup] [--no-focus] [--json]
stepwise open [--id <id>] [--pane right|bottom|popup] [--no-focus] [--json]
stepwise status [--id <id>] [--json] [--redact-secrets]
stepwise wait [--id <id>] [--timeout 110] [--on-change] [--json] [--redact-secrets]
stepwise step-done <STEP> [--id <id>] [--json]
stepwise step-status <STEP> <pending|active|done|skipped|blocked> [--id <id>] [--json]
stepwise reply <STEP> <MESSAGE> [--id <id>] [--json]
stepwise add-step [FILE|-] [--after <STEP>] [--id <id>] [--json]
stepwise update-step <STEP> [FILE|-] [--id <id>] [--json]
stepwise list [--json]
stepwise demo [--open] [--pane right|bottom|popup]
stepwise clear [--id <id> | --all]
```

## License

MIT — see [LICENSE](LICENSE).
