# stepwise

**Zero-guesswork, step-by-step instructions from Claude Code inside a tactile hardware-deck Rust TUI with a live recessed OLED Co-Pilot.**

Instead of burying exact URLs, SQL queries, callback fields, and API keys inside long scrolling chat walls, `stepwise` teaches Claude to emit crisp, zero-placeholder steps directly into a live interactive terminal pane where you and the agent work side by side.

```text
  ◢ stepwise  Configure GitHub OAuth for Local App  ██░░░░░░ 01/04      □ DECK  ■ CO-OP  □ OLED  Chalk  ◫
▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁
 ▸ Channels         3/4 │  03  Verify local environment & session schema                       ○ Mark done
  01 Register a new… ●  │ ─────────────────────────────────────────────────────────────────────────────────
   Done             ███ │ Press x (or click ▶ Run) to execute inside stepwise, or click the SQL well to copy.
 ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀ │
  02 Paste Client ID ●  │  1  Check local toolchain  Command                               ▶ Run   Copy
   2/2 saved        ███ │  $ echo "Ready on $(uname -s)/$(uname -m) at $(date -u +%H:%M:%SZ)"
 ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀ │ ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀
 ▎03 Verify local e… ●  │  2  Inspect auth_sessions columns  Query                                 Copy
 ▎ Fault E1         ▄▄▄ │  SELECT column_name, data_type FROM information_schema.columns ...
 ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀ │ ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀
  04 Hand off back … ●  │  3  Verify  ● FAULT                           f  Ask Claude to fix   v  Verify
   Verify           ▄▄▄ │  ▎ Exit 1  14ms                                                          Copy
 ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀ │  ▎ ERROR: relation "auth_sessions" does not exist
                        │ ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀
 ▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄ │▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄
  Elapsed        FAULT  │ ● Claude  Linked to 03  Verify local environment & session schema   Tab Full OLED
    ▛▀▜ ▀▀▜   ▛▀▜ ▛▀▜   │  ▸ Loaded demo guide (4 steps).
    ▌ ▐   ▌ ▪ ▌ ▐ ▛▀▜   │  ▎ ! Step 03 verify failed (exit 1): relation "auth_sessions" missing. Press f.
    ▙▄▟   ▌ ▪ ▙▄▟ ▙▄▟   │
  ⣀⣠⣴⣿⣿⣴⣠⣀⣀⣀⣀⣠⣴⣿⣿⣴⣠⣀  │
 ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀ │ › Message Claude…  (press m)                                              Send ↵
▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀
 f fix  x run  v verify  j/k channel  Space done  m message  Tab mode  ? help     ▲ Fault E1 on step 03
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

- **Tactile Field Deck & 4 Hardware Faceplates**: Cycle `Field Chalk` (default anodized light faceplate), `Synth Carbon` (dark anodized), `Radar Phosphor` (emerald/amber scope), and `ANSI` (16-color / `NO_COLOR` safe) live with `t` (persisted automatically). Legacy aliases (`tokyo`, `catppuccin`, `rose`, `nord`, `mono`, `16`) remain supported via `--theme` and `:theme`.
- **3-Way Hardware Mode Switch (`DECK / CO-OP / OLED`)**: Press `Tab` / `Shift+Tab` (or click the top switch) to glide between `DECK` (full hardware deck + 2-row OLED ticker), `CO-OP` (split deck + live OLED Co-Pilot), and `OLED` (full-height Co-Pilot screen). Press `z` (or click `◫`) for Zen mode.
- **Patchbay Channel Strip + Live Block-Art Stopwatch & Braille Oscilloscope**: Each channel card displays live telemetry (`2/3 copied`, `2/2 saved`, `Verified`, `Fault E1`) with a 3-cell micro-meter and shape-coded LED, anchored by a recessed jet-black OLED stopwatch (`MM:SS`) and live rotating Braille waveform (`IDLE` / `EXEC` / `SYNC` / `FAULT`).
- **Non-Blocking Async Command Runner & Fault LED Auto-Diagnosis**: Press `x` (or click `▶ Run`) on any `command` block, or `v` (`v Verify`) on a step's verify check. Commands execute asynchronously (cancel anytime with `Esc` or `Ctrl+x`), render inline per-block output sub-wells, and light the blinking Fault LED on non-zero exit — press `f` (or click `f Ask Claude to fix`) to send exit diagnostics straight back to Claude.
- **Inline OLED Co-Pilot (`m`) & Masked Secret Confirmation (`S`)**: Press `m` to type directly into the recessed OLED composer (`Esc` preserves your draft while live Claude replies keep streaming in). When credentials are captured via `i`, pressing `S` stages a masked preview inside the OLED (`a` commit, `d` cancel, `i` edit missing) before waking `stepwise wait`.
- **Safe Mouse Ergonomics & Stationary Selection**: Clicking any code or command well copies safely without executing; one-click exit saves inputs or preserves OLED drafts; independent 3-region scroll wheel works over Channels, Deck, and OLED; marking steps Done (`Space`), Skipped (`s`), or Undo (`u`) never moves your cursor.

## Using with Claude Code

Claude automatically activates `/stepwise` when you ask for manual setup, console walkthroughs, OAuth/DNS configuration, or debugging runbooks — or invoke it directly:

```text
/stepwise walk me through setting up GitHub OAuth for this repo
```

1. Claude inspects your local project files for real ports, URLs, and names (no `<YOUR_DOMAIN>` placeholders).
2. Claude pipes the structured steps into `stepwise load --open`.
   - Inside **tmux**, **Zellij**, **WezTerm**, or **Kitty**, `stepwise` opens or hot-reloads in a split pane automatically.
   - Outside a multiplexer, run `stepwise` in any second terminal tab/pane.
3. Work through each channel with keyboard or mouse — Claude sees your inputs, command outputs, fault diagnostics (`f`), blocker notes (`b`), and OLED messages (`m` / `S`) live, and replies straight into the OLED log via `stepwise reply`, `add-step`, and `update-step`.

## Keyboard & Mouse Reference

| Key / Action | Effect |
| --- | --- |
| `Tab` / `Shift+Tab` | Cycle 3-way hardware mode (`DECK` → `CO-OP` → `OLED` / reverse) |
| `h` / `l` or `←` / `→` | Switch focus between Channels and Deck (or OLED in `OLED` mode) |
| `{` / `}` | Previous / next visible channel from any focus or Zen mode |
| `j` / `k` or `↓` / `↑` | Navigate channels, step tactile pads, or scroll OLED log |
| `gg` / `G` · `:N` | Jump to top / bottom of focused pane · Jump directly to step `N` |
| `J` / `K` or `Ctrl+d` / `Ctrl+u` | Scroll active pane (Deck or OLED) |
| `Space` / `s` / `u` | Toggle Done / Toggle Skipped / Undo (selection stays stationary) |
| `1`–`9` | Trigger numbered pad (Open URL, Copy field, Run command, Verify, Edit input) |
| `o` / `y` / `Y` | Open URL / Safe copy focused item (never executes) / Copy full step |
| `x` / `v` | Run focused command block / Run step verify check asynchronously |
| `f` | Send active channel's failed output diagnostics to Claude |
| `Esc` / `Ctrl+x` | Cancel running command, or return focus from OLED to Deck |
| `i` | Edit input buffer (`Tab`/`Shift+Tab` cycle, `Ctrl+r` reveal secret, `Enter` save) |
| `m` | Focus inline OLED composer (`Up`/`Down` scroll log, `Esc` keeps draft, `Enter` send) |
| `S` (`Shift+S`) | Send progress to Claude (opens masked OLED confirmation when inputs are filled) |
| `n` / `b` | Edit channel note / Mark channel Blocked and alert Claude |
| `:` / `/` | Command palette (`:deck`, `:coop`, `:oled`, `:theme`, `:fault`, `:cancel`, `:export`, `:q`) / Channel search (`Ctrl+u` clear, `Ctrl+n`/`p` match) |
| `t` / `z` | Cycle hardware faceplate (`Field Chalk`, `Synth Carbon`, `Radar Phosphor`, `ANSI`) / Toggle Zen mode |
| `p` / `Ctrl+p` · `[` / `]` | Open Guide picker / Cycle saved guides |
| `?` / `q` | Toggle scrollable controls modal / Quit (cancels active run) |
| **Mouse** | Hover & click channels, mode switch, pads, Copy/`▶ Run`/`v Verify`/`f` buttons, OLED composer & confirm tray; independent 3-region scroll wheel |

## CLI Commands

```text
stepwise [ui] [--id <id>] [--theme auto|chalk|carbon|phosphor|ansi]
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

Legacy `--theme` aliases (`tokyo`, `catppuccin`, `rose`, `nord`, `mono`, `16`, `field-chalk`, `synth-carbon`, `radar-phosphor`) are automatically mapped to the corresponding hardware faceplate.

## License

MIT — see [LICENSE](LICENSE).
