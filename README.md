# stepwise

**Zero-guesswork, step-by-step instructions from Claude Code — inside a fast, vim- and mouse-friendly Rust TUI.**

Instead of burying exact URLs, SQL queries, callback fields, and API keys inside long scrolling chat walls, `stepwise` teaches Claude to emit crisp, zero-placeholder steps directly into a live interactive terminal pane where you and the agent work side by side.

```text
╭─ ◆ stepwise │ Configure GitHub OAuth for Local App ──── 1/4 ━━╸─────── 25% ● live ◐ Tokyo ◫ ─╮
╭ Steps ──────────────────╮╭ Step 3/4 ──────────────────────────────────────────────────────────╮
│ ✓  1. Register OAuth App││  Verify local environment & session schema               ○ TODO    │
│ │                       ││                                                                    │
│ ▸  2. Paste Credentials ││  Press `x` (or click ▶ Run) to execute right inside stepwise.      │
│ ┆                       ││  ────────────────────────────────────────────────────────────────  │
│▎○  3. Verify DB Schema  ││  ╭─ [1] COMMAND · Check local toolchain ── [x ▶ Run] ─ [y Copy] ─╮ │
│ ┆                       ││  │ echo "Ready on $(uname -s)/$(uname -m)"                       │ │
│ ○  4. Hand off to Claude││  ╰───────────────────────────────────────────────────────────────╯ │
│                         ││                                                                    │
│                         ││  ╭─ VERIFY CHECK ─────────────────────────────────── [v ▶ Verify]─╮│
│                         ││  │ echo "auth_sessions OK: id, user_id, provider, expires_at"     ││
│                         ││  ╰───────────────────────────────────────────────────────────────╯│
╰─────────────────────────╯╰────────────────────────────────────────────────────────────────────╯
 ✓ Done  ⊘ Skip  ! Stuck  ✎ Message  ↗ Send to Claude  ? Help
 j/k step · Space done · o open · y copy · x run · v verify · i input · m msg · : cmd · t theme · z zen
```

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/yoyocharlie/stepwise/main/install.sh | bash
```

Installs:
- The `stepwise` Rust binary to `~/.local/bin/stepwise` (prebuilt macOS/Linux `arm64`/`x86_64` binary with automatic `cargo` fallback)
- The Claude Code skill to `~/.claude/skills/stepwise/`

Options:
- Install into the current project (`.claude/skills/stepwise`): add `-s -- --project`
- Also install for Codex / other agents (`~/.agents/skills/stepwise`): add `-s -- --all-agents`
- Try the interactive TUI right away: `stepwise demo && stepwise`

## Update, Doctor & Uninstall (Built Into CLI)

Once installed, manage `stepwise` directly from the CLI:

```bash
stepwise update             # SHA-256 verified binary self-update + refresh Claude skill
stepwise update --check     # Check if a newer release is available
stepwise doctor             # Verify binary, PATH, skill, clipboard, browser & multiplexer
stepwise uninstall          # Interactive uninstall (or `stepwise uninstall --yes`)
```

Or uninstall without the binary:

```bash
curl -fsSL https://raw.githubusercontent.com/yoyocharlie/stepwise/main/uninstall.sh | bash
```

Add `--keep-data` to either uninstall command to preserve saved guides and theme config in `~/.local/state/stepwise`.

## Highlights

- **Connected Timeline & 6 Curated Themes**: Cycle `Tokyo`, `Catppuccin`, `Rosé Pine`, `Nord`, `Mono`, and `ANSI` live with `t` (persisted automatically), or press `z` for full-width Zen focus mode.
- **Inline Command Runner & One-Key Verify**: Press `x` (or click `[x ▶ Run]`) on any `command` block, or `v` (`[v ▶ Verify]`) on a step's verify check. Output renders inline (`OUTPUT · ✓ exit 0 · 8ms`) and syncs back to Claude via `stepwise status`/`wait`.
- **Vim Command Palette (`:`) & Quick Messaging (`m`)**: Jump directly to step 3 with `:3`, switch themes with `:theme rose`, export full Markdown with `:export`, or press `m` to send a custom message straight back to Claude.
- **Full Mouse + Hover Support**: Hover and click steps, URL pills, `[y Copy]` (with instant inline `✓ Copied` flash), `[x ▶ Run]`, `[v ▶ Verify]`, input boxes, theme/Zen toggles, and footer pills — plus per-pane scroll wheel.
- **Stationary Selection**: Marking steps done (`Space`), skipped (`s`), or undoing (`u`) never jerks your cursor away from the step you're looking at.

## Using with Claude Code

Claude automatically activates `/stepwise` when you ask for manual setup, console walkthroughs, OAuth/DNS configuration, or debugging runbooks — or invoke it directly:

```text
/stepwise walk me through setting up GitHub OAuth for this repo
```

1. Claude inspects your local project files for real ports, URLs, and names (no `<YOUR_DOMAIN>` placeholders).
2. Claude pipes the structured steps into `stepwise load --open`.
   - Inside **tmux**, **Zellij**, **WezTerm**, or **Kitty**, `stepwise` opens or hot-reloads in a split pane automatically.
   - Outside a multiplexer, run `stepwise` in any second terminal tab/pane.
3. Work through each step with keyboard or mouse — Claude sees your inputs, command outputs, blocker notes, and `m`/`S` handoffs live and can reply inline via `stepwise reply`.

## Keyboard & Mouse Reference

| Key / Action | Effect |
| --- | --- |
| `j` / `k` or `↓` / `↑` | Move step (sidebar) or action item (detail pane) |
| `h` / `l` or `←` / `→` / `Tab` | Switch focus between Steps and Detail pane |
| `gg` / `G` · `:N` | Jump to first / last step or item · Jump directly to step `N` |
| `J` / `K` or `Ctrl+d` / `Ctrl+u` | Scroll detail card down / up |
| `Space` | Toggle current step Done (`✓`) (selection stays put) |
| `s` / `b` / `u` | Toggle Skipped (`⊘`) / Mark Blocked with note (`!`) / Undo |
| `o` | Open focused (or first) URL in browser |
| `y` / `Y` | Copy focused item (native + OSC 52) / Copy entire step |
| `x` / `v` | Run focused command block / Run step verify check |
| `1`–`9` | Trigger numbered URL, field, command/query block, or input |
| `i` / `n` | Edit input field (`Ctrl+r` reveal secret) / Add step note |
| `m` / `S` (`Shift+S`) | Send custom message / Send progress & inputs back to Claude |
| `:` | Open Vim command palette (`:send`, `:theme`, `:zen`, `:export`, `:q`) |
| `t` / `z` | Cycle theme (6 built-in) / Toggle Zen focus mode |
| `/` · `p` · `[` / `]` | Filter steps · Open guide picker · Cycle guides |
| `?` / `q` | Toggle help overlay / Quit |
| **Mouse** | Hover & click steps, URLs, copy/run/verify buttons, inputs, pills; scroll |

## CLI Commands

```text
stepwise [ui] [--id <id>] [--theme auto|tokyo|catppuccin|rose|nord|mono|ansi]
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
stepwise update [--check] [--version <tag>] [--from-source] [--skill-only] [--project] [--all-agents] [--force] [--json]
stepwise uninstall [--yes] [--keep-data] [--project] [--dry-run] [--json]
stepwise doctor [--json]
```

## License

MIT — see [LICENSE](LICENSE).
