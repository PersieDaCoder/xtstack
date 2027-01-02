# XTStack

A native desktop app and command-line client for Azure DevOps work items and pull requests, across several accounts and organizations at the same time. Written in Rust with [Rune](https://github.com/anomalyco/rune). **No browser engine inside.**

![Home](screenshots/home.png)

The app follows the Night Ascent design system: [DESIGN.md](DESIGN.md) is the source of truth for its visual language, components, screen patterns, UX rules and accessibility.

## XTStack compared with Azure DevOps in a browser

| Metric | XTStack | Azure DevOps in a browser |
|---|---|---|
| RAM at idle | 81 MB | 458 MB |
| RAM after real use | 177 MB | 921 MB |
| CPU at idle | 0.0% | 1.1% |
| Time from start to usable | 0.24 s | 6.8 s |
| Installed size | 100 MB | nothing to install |

Measured on one Mac: Apple M4, 16 GB RAM, macOS 27.0.

**Features**

| Task | XTStack | Browser |
|---|---|---|
| Work items from several organizations in one list | Yes | No |
| Several accounts signed in at the same time | Yes | One per browser profile |
| Home screen: your PRs, reviews, gaps and news | Yes | Partly, per organization |
| Create, edit, comment, delete work items | Yes | Yes |
| Sprint backlog and taskboard | Yes | Yes |
| Queries | Yes, saved on your computer | Yes, shared with the team |
| Pull request review, vote, merge | Yes | Yes |
| Scriptable CLI and raw REST API access | Yes (`xtstack`; any Azure DevOps endpoint via `xtstack api`) | No |
| Boards outside a sprint, capacity, pipelines, wiki, test plans | Desktop app: **No**; CLI: yes (typed commands and `xtstack api`) | Yes |

**Table customization:** every data table (Work, Sprint backlog, Query results, Pull requests) has a **Columns** control for showing or hiding optional columns; ID and Title always stay visible so rows remain identifiable. **Settings > Tables** sets per-table columns and order, chooses a Compact / Comfortable / Spacious row density, and resets columns, order and drag-resized widths, with **Show all** and **Reset table** actions. Click a column header to sort. Work, Sprint and Pull requests layout is saved on this computer; Query columns are saved with the query. The Columns menu also links straight to the matching Settings tab.

**Themes and fonts:** **Settings > Theme** shows a picture of each theme: Night Ascent (the default), Gruvbox, Kanagawa and Catppuccin. **Settings > Mode** switches dark and light, and follows the system until you pick one. **Settings > Font family** lists every font installed on your computer, with one choice for titles and text and one for data and code. All choices apply at once and are remembered on this computer. Restart XTStack to see a font that you installed while it was open.

**One type and spacing system:** every screen uses the same named type roles and the same spacing ladder — 14/22 reading prose (including editors), 13/20 UI copy and row titles, 13/18 single-line fields, 11/16 labels/data, 16px screen gutters, 34px form/fact rows, 30px fields, 32px info footers and 48px action footers. See [DESIGN.md](DESIGN.md) §4 and §5 for the scales.

## Download and install

Get the files from the [Releases page](https://github.com/PersieDaCoder/xtstack/releases/latest). `SHA256SUMS` lists the checksums.

XTStack checks GitHub for the latest release when it starts. **Settings > Updates** shows the current version, checks again, and can download and install a newer release in place: macOS replaces the app bundle, Windows runs the setup silently, and Linux replaces an AppImage. Every download is verified against the release's `SHA256SUMS` before it is installed, and the app restarts into the new version. Linux packages (deb, rpm, pkg.tar.zst), portable Windows copies, and development builds cannot update themselves; they keep the **Open release** button. Versions before the first OTA-capable build only open the release page, so that first copy is a manual install.

### Windows

Run `xtstack-<version>-windows-x86_64-setup.exe`. It needs no administrator rights and adds a Start menu entry, a desktop shortcut, an uninstaller, and the CLI folder to your user PATH. Open a new terminal to use `xtstack`. A portable `.zip` is also available; run `cli\xtstack.exe` from it.

The files are not signed, so SmartScreen can stop the first start. Select **More info**, then **Run anyway**.

### macOS

Open the `.dmg` and drag **XTStack** to **Applications**. The app is not notarized by Apple, so macOS stops the first start. Open **System Settings > Privacy & Security** and select **Open Anyway**, or run:

```bash
xattr -dr com.apple.quarantine "/Applications/XTStack.app"
```

To put the CLI on PATH, run the installer inside the app (or in `xtstack-<version>-macos-<arch>-cli.tar.gz`):

```bash
/Applications/XTStack.app/Contents/Resources/install-cli.sh
```

It installs `xtstack` to `~/.local/bin` and adds that folder to your zsh, bash, fish or sh profile. Open a new terminal to use `xtstack`.

### Linux

Debian 12, Ubuntu 22.04 or later:

```bash
sudo apt install ./xtstack-*-linux-x86_64.deb
```

Fedora:

```bash
sudo dnf install ./xtstack-*-linux-x86_64.rpm
```

openSUSE Tumbleweed:

```bash
sudo zypper install --allow-unsigned-rpm ./xtstack-*-linux-x86_64.rpm
```

Arch:

```bash
sudo pacman -U ./xtstack-*-linux-x86_64.pkg.tar.zst
```

Any other distribution, with the AppImage:

```bash
chmod +x xtstack-*-linux-x86_64.AppImage
./xtstack-*-linux-x86_64.AppImage
```

A `.tar.gz` with `install.sh` is also available; `install.sh` installs to `~/.local/bin` and adds it to your shell profile. Linux needs glibc 2.35 or later (not RHEL 9), a Vulkan driver, and a Secret Service (GNOME Keyring or KWallet) to save your PATs.

## First start

1. Open the app and add your organization.
2. Create a personal access token (PAT) in Azure DevOps with these scopes.
3. Paste it, select your projects and save.

| Scope | Select | Used for |
|---|---|---|
| Work Items | Read & write | My work, Sprint, Query |
| Code | Read & write | Pull requests |
| Build | Read | Pull request checks |
| Identity | Read | The name of the account |
| Project and Team | Read | The list of projects and teams |

On macOS PATs are kept in a 0600 permission file in `~/.config/xtstack/secrets` so app updates do not prompt for the login keychain password. On Windows and Linux PATs stay in Windows Credential Manager or Secret Service. To try the app without an account, start it with `--demo`.

## Current limits

> [!WARNING]
> Version 0.1.7. Saving from the screens and the CLI is tested with fake data only. Make your first change of each kind on a test item or a test pull request.

- **Sync** (top bar, Cmd+R on macOS, Ctrl+R elsewhere, or F5) reads the newest data now: lists, Home and the open work item or pull request. It does not use kept replies.
- The app looks for changes by others every 2 seconds while its window has focus (every 5 seconds beside another window, every 30 seconds after 10 minutes, and at once when you come back) and reads only what changed: your work items, the items on the screen, and the open pull request. Votes, pushes and new pull requests show in about 8 seconds. Comments on pull requests that are not open are looked at in turns, so they can take a minute or two.
- As a safety net, lists are read again every 2 minutes. A work item is read again when its revision changed, and in full at least every 10 minutes. So a renamed person or area can show the old name for that long.
- Who you are (`connectionData`), work item types, the project list and file contents are reused for a while; a change to an account or PAT drops them.
- `XTSTACK_SYNC=1` (desktop app, experimental, off by default) reads only the work items that changed, with the reporting revisions of Azure DevOps and a watermark in `sync.json`. A change can then take up to 15 minutes to show if Azure DevOps does not report it, and renamed areas or iterations up to 1 hour.
- My work lists only items assigned to you. Use Query, Sprint, an ID or a URL for others.
- A pull request with your commits shows only if you are also its author or a reviewer.
- A deleted work item can be restored only from the message that appears after the delete.

## API evals

Offline Azure DevOps request evals live in [`crates/xtstack-core/EVAL.md`](crates/xtstack-core/EVAL.md) (request counts, bytes, simulated latency, limits) and [`crates/xtstack-core/PUSH.md`](crates/xtstack-core/PUSH.md) (Service Hooks/push options). No network or PATs.

Merged `v0.1.2` vs `v0.1.1` on the invented 2-org / 3-project world (30 open items per project, 12 open PRs, simulated 50 ms round trip, invented payloads):

- Common actions: **−45% requests**, **−59% bytes**, **−45% simulated wait**
- Idle hour: **1536 -> 810 requests**, **17.8 -> 6.8 MB**; with `XTSTACK_SYNC=1`: **729 requests**
- Best action: compare iterations **24 -> 3 requests**, **96.8 -> 8.8 KB**
- Writes stay unchanged; **not near 1000x**. Real Azure DevOps latency, payload sizes and rate limits are not measured.

```bash
cargo run -p xtstack-core --example ado_eval
cargo test -p xtstack-core --test request_budget_tests --test reuse_tests --test request_count_tests --test request_traffic_tests --test request_size_tests
```

## Screens

![My work](screenshots/work-selected.png)
![Pull request review](screenshots/review-split.png)
![Sprint taskboard](screenshots/sprint-taskboard.png)

***The screenshots show demo data***


## Command-line tool

`xtstack` is the command-line client for the same accounts, routes, audit log and PATs as the desktop app. The desktop binary is `xtstack-gui`; the CLI binary is `xtstack`.

```bash
# Add an account. The PAT is read from the prompt or from standard input, never from argv.
xtstack auth login --org varkeyeducation --project "Product Development - SXP" --pat-stdin < pat.txt
xtstack auth list --json

# Work items
xtstack item list --top 20
# Filters combine with AND; repeat a filter (or comma-separate values) for OR.
xtstack item list --state Active,Resolved --type Task,Bug --json
xtstack item list --assignee alice@example.com,bob@example.com --tags backend,api --all --json
xtstack item show 43731
xtstack item update 43731 --state Active --field RemainingWork=4 --dry-run
xtstack item update 43731 --state Active --field RemainingWork=4 --yes
xtstack item create --type Task --title "Fix login" --description "Steps" --parent 43731 --yes
xtstack item comment 43731 --text "Tested on dev" --yes

# Queries, sprints, metadata
xtstack query run --wiql "SELECT [System.Id] FROM WorkItems WHERE [System.State] = 'Active'"
xtstack sprint list
xtstack sprint items --sprint "Sprint 17"
xtstack meta types

# Pull requests
# Inside an Azure DevOps clone, create reads the repository, branch, title and work item from git.
xtstack pr create --target develop --dry-run
xtstack pr list --to-review
# Filters combine with AND; repeat a filter (or comma-separate values) for OR.
xtstack pr list --repo TMRW-Graph --contributor "Veronica" --status merge-conflicts --json
xtstack pr list --mine --status draft,auto-complete
xtstack pr list --creator "Sam" --status completed --top 20
xtstack pr list --reviewer "Dana" --status all --search rebase --json
xtstack pr show <url-or-id>
xtstack pr diff <id> --file src/app.ts
xtstack pr comment <id> --file src/app.ts --line 42 --text "Nit" --yes
xtstack pr vote <id> --vote approve --yes
xtstack pr complete <id> --strategy squash --delete-source --yes

# Admin and every other REST endpoint
xtstack project list
xtstack team list --project "Product Development - SXP"
xtstack pipeline list
xtstack api GET "/_apis/wit/workitems/43731?api-version=7.1"
xtstack api POST "/_apis/wit/workitems/$Task?api-version=7.1" --body-file task.json --yes
```

### Let an agent move the window

An agent that can run a shell command (Claude Code, Codex and others) can move the running app: show a screen, open an item or a pull request, sort, filter and search. Turn it on in **Settings > Agents**; it is off by default. The `gui` commands never write to Azure DevOps.

```bash
xtstack gui state --json
xtstack gui show work
xtstack gui sort changed --desc
xtstack gui filter state=Active
xtstack gui open pr 123
xtstack gui file src/app.ts --line 42
xtstack gui back
```

A move looks the same as your own click, and it can occur while you type. Unsent text is kept. `--focus` brings the window to the front, `--launch` starts the app, `--no-wait` replies before the data is there, and `--demo` moves the demo app.

Global flags: `--org`, `--project`, `--account`, `--team`, `--json`, `--dry-run`, `--yes`, `--quiet`, `--config-dir`, `--data-dir`.

Writes show a preview and ask before sending unless `--yes` is passed; `--dry-run` never sends. Deletes need a matching `--confirm` value. The CLI writes the same `audit.jsonl` as the app. For headless use without a keychain, set `XTSTACK_PAT` together with `--org` (and `--project`): the PAT is used for that process and not saved.

The CLI accepts only personal access tokens (PATs), same as the desktop app. It shares the credential store and the same config/data folders (`xtstack paths`). On Linux and Windows it reads PATs saved by older app builds and keeps the new entries readable by both.

An agent skill is included at `.agents/skills/xtstack/SKILL.md`. `.claude/skills` links to `../.agents/skills`, so Claude Code and clients that read `.agents/skills` (Codex, Pi and others) use the same skill.

### Install the CLI

The desktop packages include the CLI alongside the GUI:

- Linux packages install `/usr/bin/xtstack` and `/usr/bin/xtstack-gui`; `install.sh` in the `.tar.gz` installs to `~/.local/bin` and adds it to the shell profile.
- macOS `XTStack.app/Contents/MacOS/xtstack` is the CLI. Run `/Applications/XTStack.app/Contents/Resources/install-cli.sh` or `install.sh` in `xtstack-<version>-macos-<arch>-cli.tar.gz` to install it to `~/.local/bin` and add it to the shell profile.
- Windows installs `xtstack.exe` in `%LOCALAPPDATA%\Programs\XTStack\cli` and adds that folder to the user PATH.

From source:

```bash
cargo install --path crates/xtstack-cli
xtstack completions bash > ~/.local/share/bash-completion/completions/xtstack
```

## Build from source

```bash
cargo run -p xtstack-app -- --demo
cargo run -p xtstack-cli -- --help
cargo test --workspace
```

Set up the commit checks once for each clone. [prek](https://prek.j178.dev) is a Git hook manager written in Rust:

```bash
brew install prek   # or: cargo install --locked prek
prek install --allow-missing-config
```

`git commit` then runs the checks in `prek.toml`. If the formatter changes a file, stage the file and commit again.

- **Rust files:** format, lint, type check, unused dependencies, file names and file length.
- **Files of `packages/` (Blood):** type check, lint, dead code, copied code, file names and file length, then the builds and the tests. The type check reads all packages, because a change can break a caller in another file. The other checks look only at the staged files: breaks in them, the programs they are part of, and the tests next to them. To run all tests: `blood test --timeout 500`.

A tag such as `v0.1.0` publishes a release from GitHub Actions.

Third-party software: [THIRD-PARTY.md](THIRD-PARTY.md).
