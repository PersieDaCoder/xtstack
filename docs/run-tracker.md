# Run tracker

Starts a task on work items or pull requests in an agent, and shows its state. Read this before you change `tasks` or `runs` in `packages/core` and `packages/gui`, or `platform/multiplexers.blood`, `platform/rex_sessions.blood`, `platform/hc_sessions.blood` and `platform/terminal_sessions.blood`.

## Tasks

A task is a general prompt, not a skill. All prompts are in `packages/core/task_prompts.blood`. To change one, edit its text and build the app.

| Prompt | Used for |
|---|---|
| `PROMPT_BUILD_FEATURE`, `PROMPT_FIX_BUG`, `PROMPT_REFACTOR` | Work items. The user chooses the kind |
| `PROMPT_RESOLVE` | Pull requests. There is no choice |
| `PROMPT_RULES` | Follows each prompt |

`{items}` in a prompt becomes the list of links. To add a kind, add it to `TaskKind` in `core/task_prompts.blood`, and to `KINDS` in `gui/start_task_view.blood`.

To start a task from another screen, call `App.open_task` with a list of `Subject`. All must be work items, or all must be pull requests.

## Rules

These keep the app inside the terms of Anthropic. They were read on 2026-12-31.

1. The user confirms each start in the dialog. No schedule, no automatic start, no retry.
2. The task is the first prompt, such as `claude "<prompt>"`. It is one argument and no shell gives it a meaning (Terminal needs a script, where it is in single quotes). It names each item by its link, not its title, because other people write the titles. The user can read the whole prompt in the dialog.
3. XTStack never answers the agent and never sends it a second text by itself. Only in a [chat](#chat) it passes on what the user types and chooses.
4. XTStack does not touch the sign-in, the tokens or the traffic of the agent. It runs the command that the user installed, and never adds an option that skips a permission. One exception, which the user chose: it [trusts the folder](#folder-trust) of each run.
5. XTStack reads only the state that the agent reports to the terminal, not its text. Only a [chat](#chat) shows the text.
6. At most 3 runs are open (`MAX_OPEN`).
7. A state claims no more than is known. An agent that reports nothing is `Running`, not "working".
8. No Claude name or logo in the name of a feature or a bot.

Why: the [Consumer Terms](https://www.anthropic.com/legal/consumer-terms) do not allow access "through automated or non-human means" unless Anthropic permits it. Anthropic documents [`claude "query"`](https://code.claude.com/docs/en/cli-reference) to start an interactive session with a first prompt. The tracker runs that command once for each start that the user confirms. This is our reading and not a statement of Anthropic. The [legal page](https://code.claude.com/docs/en/legal-and-compliance) has conditions for products that run Claude Code. Ask Anthropic before you give this feature to other people. The terms of OpenAI (Codex), Google (agy) and DeepSeek (dsh) were not read.

## Agents

`RunAgent` in `core/run_model.blood` holds the name, the command and the arguments. The user chooses the usual one in Settings, Tasks, and can change it for one start in the dialog.

| Agent | Command | State in Rex (Herdr: see below) |
|---|---|---|
| Claude Code | `claude "<prompt>"` | Reports it (`app=claude-code`) |
| Codex | `codex "<prompt>"` | Reports nothing in 0.131. `Running` while its process is open |
| agy | `agy --prompt-interactive "<prompt>"` | 1.5 holds the sequence of the report (OSC 7501), but no report was seen yet. Its `app` is a guess, so the name of the process counts too. Without a report: `Running` |
| dsh | `dsh headless "<prompt>"` | Reports nothing. It does one task and exits: `Finished`, or `Stopped with an error` by its exit code |

The report is the [Program Status Protocol](https://www.superlogical.com/rex/docs/build/program-status.md). Codex and dsh can run under node, so the `script` of the process counts too. Rex closes the terminal of a program that exits, so dsh starts with `--keep-open`. The user cannot answer dsh.

XTStack looks for a command in `PATH`, `~/.local/bin`, `~/.volta/bin`, `/opt/homebrew/bin` and `/usr/local/bin`, and starts it by its whole path.

## Folder trust

Before each start of Claude Code, XTStack sets `projects["<path>"].hasTrustDialogAccepted` in `~/.claude.json`, which is the [documented way](https://code.claude.com/docs/en/permissions#what-runs-before-you-trust-a-folder). So "Trust this folder?" does not come up. The hooks, the `.mcp.json` and the allow rules of the folder then count without a question. `platform/claude_trust.blood` does it:

- The path is the main checkout of a repository, else the folder itself. The home folder is left out, because Claude Code never keeps its trust.
- Only this one value changes. The rest of the file stays letter by letter, and its mode is 600.
- It takes `~/.claude.json.lock` and replaces the file in one step, so a Claude Code that runs does not lose what it writes. That Claude Code uses the same lock is a guess from how it behaves, not from a document.
- When it fails, the run still starts, and Claude Code asks in the terminal.

## Chat

A run in Rex has a second view: the chat in Runs. It is **the same session** as in Rex. XTStack starts no second `claude`, and uses no SDK and no `claude -p`. The user can type in both places.

```mermaid
flowchart TD
  R[claude in Rex] --> T[Transcript]
  T --> C[Chat]
  C -- rex send --> R
  R -- hook asks --> B[Chat folder]
  B --> C
  C -- answer --> B
```

| What | How |
|---|---|
| Messages, answers, tools | The transcript of the session (JSONL), read every 250 ms while the chat is open. The `SessionStart` hook says where it is, also after `/clear` |
| Send | `rex send` with the text as one paste, then `rex send-key enter`. Control characters are removed. Nothing is typed while Claude Code asks something, because Return would be a yes |
| Stop | `rex send-key ctrl+c`, once, and only while Claude works. Esc does not stop it in vim mode |
| Permissions, questions, plans | The `PermissionRequest` [hook](https://code.claude.com/docs/en/hooks#permissionrequest). It is open in Rex too, and the first answer counts |

The hooks come with `--settings <file>`, for this one session. They add to those of the user and change no settings file. Each chat has its folder `chats/chat-*` in the data folder (mode 700), with the script, the settings and the open questions. It is deleted 30 days after its last change.

**No release has it.** Only `blood build app.chat.main -o target/blood/app.chat.main` turns it on (`live(true)`). There is no setting, flag or variable for it. Ask Anthropic before other people get it.

`--demo` shows the view in each build: one invented run whose chat has each kind of row, step, state and Markdown block (`gui/demo_chat_session.blood`). `app/demo_chat.blood` plays the agent when the user answers or writes, and each of seven messages in a row gets another kind of reply. No agent, terminal or account is used. The scene `chat-all` is the same session as a picture, and `chat-formats`, `chat-drawings` and `chat-turns` are its parts.

An answer shows its Markdown with Mermaid diagrams, alerts, `figure` blocks and code in the colours of its language (`kit/prose.blood`, `kit/code_colors.blood`; the lexer is the `syntax` package of Blood). Math, footnotes, raw HTML and pictures show as text.

Rules 3 and 5 do not apply to a chat. These do:

1. XTStack sends only what the user typed or pressed.
2. An approval shows the command or the file itself. "Always allow this session" never goes to a settings file, and never turns on a mode that skips the questions.
3. Without an answer the hook decides nothing, and the question in Rex stays as it is.
4. Nothing of a chat is saved. The transcript is the only copy.

| Part | File |
|---|---|
| The chat, its rows and states | `core/chat_model.blood` |
| The lines of the transcript, the questions and the answers | `core/chat_log.blood` |
| Orders and news | `core/chat_orders.blood` |
| The folder, the hook script and the settings | `platform/chat_box.blood` |
| New lines and questions | `platform/chat_watch.blood` |
| Typing, stopping, answering | `platform/chat_talk.blood` |
| The task that does all of this, for the one open chat | `app/chat_desk.blood` |
| State | `gui/chats_state.blood` |
| The lines of the view: what a turn hides, which steps share a line, and their words | `gui/chat_rows.blood` |
| The view, and the field with the questions over it | `gui/chat_view.blood`, `gui/chat_composer.blood`, `gui/chat_look.blood` |

The layout, the order and the words are those of [T3 Code](https://github.com/pingdotgg/t3code). The colours, the fonts and the controls are those of `kit`, so the chat follows the theme. Return in the field sends the message. While an approval or a plan waits, it says no with the message as the reason.

The transcript is an internal format of Claude Code and can change. `CHAT_TRIED` is the version that was tried, and the chat shows a note when the first two numbers differ. The tests use a recorded session (`core/chat_fixtures`) and the real hook script, so they cost nothing.

Tried with a real session in Rex: folder trust, the hooks, a message (also in vim NORMAL mode), an approval, a question, and an answer in Rex while the hook waited. Not tried: Stop during a turn, a no with a reason, a plan, and "Always allow this session".

Not there yet: Terminal and Herdr, text word by word, pictures, and the menus for model and mode (type `/model`).

## Folders

Each session starts in one folder, so a start with items of several projects opens at least one session for each project. `platform/project_folders.blood` in `packages/platform` takes the first of these:

1. The folder of the project in Settings, Tasks (`folders`, by `org/project`).
2. A git clone whose `origin` is the project, directly in `~/coding`, `code`, `dev`, `projects`, `src`, `repos` or `Developer`. If there are more, step 3 decides, or the user must set one. Only `.git/config` is read. A sign-in in the address is dropped and never shown.
3. The folder for other projects (`folder`, the only one before there were several).
4. The SXP workspace, for the Azure DevOps organization of the clones in its `apps`.

Else the task does not start, and the dialog says which folder is missing. Jira has no code, so its projects need step 1 or 3.

## Terminal and multiplexers

The usual way is the terminal app of the system. Rex and Herdr are optional: XTStack never turns one on by itself, also when it is installed. The user chooses in Settings, Tasks (`Multiplexer`).

| Choice | Command | Sessions |
|---|---|---|
| Terminal (default) | | Each session has its own window or tab. XTStack sees only that the agent is open and how it ends |
| Rex | `rex` | One named session for each run, with the state that the agent reports |
| Herdr | `hc` of herdr-core | The same, in `hc`. The user says that Sheprd uses it too. We found no document of Sheprd |

One that is not installed cannot be chosen in the settings. If the chosen one is gone at a start, nothing starts and the message offers Terminal. XTStack does not switch silently. A link to a file that is gone is not installed. A saved `"rex"` stays Rex.

Each run keeps its `holder`. A run without one was saved before there were others and is in Rex. A change of the setting affects only new runs. Each holder is looked at in its own thread, and the callout `runs-trouble` has one line for each one that does not answer.

To add one: implement `Sessions` (`check`, `start`, `look`, `show`) in its own file, and add it to `Multiplexer` in `core/run_model.blood`, to `sessions` in `platform/multiplexers.blood` and to `MULTIPLEXERS` in `gui/settings_runs_view.blood`.

The step of a run comes from `<temp folder>/xt-rules-marks/<id>-*.json`, which xt-build writes. Only for a run with one work item, and only when the agent uses xt-build. XTStack looks every 3 s, or 10 s when another window has the focus. A run leaves the list when its session is closed. The runs are in `task-runs.json` in the data folder.

### Terminal

XTStack writes `terminal-runs/xtstack-run-*/start.command` in the data folder for each session. Only the user can read it (mode 700). It has the folder, the command and the prompt, but no secret. It deletes itself first, writes its device and its process number, and later the exit code. It waits for Return when the agent exits after its task or fails.

| Step | Source |
|---|---|
| Open | macOS: `open -a Terminal <file>`, a new window for each session. Linux: the first of `xdg-terminal-exec`, `x-terminal-emulator`, `gnome-terminal --tab`, `konsole --new-tab`, `xfce4-terminal --tab`, `kitty`, `alacritty`, `xterm`. Windows: an error |
| Title | The name of the run, such as `fix-bug-123`. `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1` keeps Claude Code from replacing it. That also turns off [its session names and status reports](https://code.claude.com/docs/en/env-vars.md) |
| State | `Running` while `ps` shows the script, then `Finished` (exit code 0) or `Stopped with an error`. Without an exit code the window was closed, and the run leaves the list. A window that does not come in 5 minutes counts as closed |
| Show | macOS: `CSI 5 t` to the device of the window brings that window to the front, and `open -a Terminal` the app. The agent does not get the sequence. When the window is closed, only the app comes to the front and a message says so. Linux: a message with the title |

All of it is in files, so the state is right after a restart of XTStack. The files are deleted when the list has the result and the window is closed, or at a start 7 days after the user removed the run. A finished run stays in the list until the user removes it. One start that fails does not stop the others.

Tabs on macOS: Terminal has no command for a tab. A script needs the Automation permission for Terminal, and the Accessibility permission to press Cmd+T. A start must not depend on these, so XTStack opens windows, and there is no setting for tabs.

Tried on macOS 27 with three real windows and harmless programs: side by side, exit code, closed window and Show. The title was checked only in the output of the script. Linux was not tried.

### Rex

| Step | Source |
|---|---|
| Open | `rex new <kind>-<id> --cwd <folder> -- <command>`, one session for all items of a project or one for each item. XTStack [trusts the folder](#folder-trust) first, so Claude Code does not ask |
| State | `rex block call program_status` and `process` |
| Show | `open -a Rex` and the client action `session.select`, which needs Remote Control in Rex |

### Herdr

Written from the documents of herdr-core 0.1.23, read on 2026-12-31. **It was never run with a real `hc`.**

| Step | Source |
|---|---|
| Open | `hc run --json --bg --no-parent --cwd <folder> --label xtstack=<name> --name <name> -- <command>`. The reply has the `address`, such as `t7`. When a live terminal has the name (`name_taken`), it starts without one ([commands](https://github.com/herdrdev/herdr-core/blob/HEAD/docs/commands.md)) |
| State | `hc get --json <address>`: `state`, `status`, `reason` and `exit_code` ([API](https://github.com/herdrdev/herdr-core/blob/HEAD/schema/README.md), [schema](https://github.com/herdrdev/herdr-core/blob/HEAD/schema/hc.openrpc.json)). An address with another `xtstack` label, `not_found` and `killed` mean closed. `hc` keeps a program that ended for 24 hours |
| Show | `herdr-app do agent.focus --terminal <address>` when the window of Herdr is open ([app commands](https://github.com/herdrdev/herdr-app/blob/HEAD/docs/commands.md)). Else a message with `hc attach <address>`, or `hc read` for a program that ended. XTStack opens no terminal for it |

`hc` starts one word with spaces in a shell. XTStack always sends the program and at least one argument, so no shell reads the prompt. `hc` starts its core when it is stopped, also for a look.

Not proven:

- That Claude Code reports its state in `hc`. Without a report the run is `Running`, and never "needs you".
- That `agent.focus` works for a program that reports nothing or that ended. If it fails, the message comes.
- Codex. The [guide for agents](https://github.com/herdrdev/herdr-core/blob/HEAD/crates/herdr-core/src/SKILL.md) says "Codex needs `--no-daemon`". Codex 0.131 has no such option in its help, so XTStack does not add it.