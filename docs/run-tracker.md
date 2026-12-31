# Run tracker

Starts a task on work items or pull requests in an agent, and shows its state. Read this before you change `tasks` or `runs` in `crates/xtstack-core/src` and `crates/xtstack-ui/src`, or `crates/xtstack-platform/src/rex_sessions.rs`.

## Tasks

A task is a general prompt, not a skill. All prompts are in `crates/xtstack-core/src/tasks/prompts`. To change one, edit its file and build the app.

| File | Used for |
|---|---|
| `build-feature.md`, `fix-bug.md`, `refactor.md` | Work items. The user chooses the kind |
| `resolve.md` | Pull requests. There is no choice |
| `rules.md` | Follows each prompt |

`{items}` in a prompt becomes the list of links. To add a kind, add it to `TaskKind` in `task_prompts.rs`, and to `KINDS` in `start_task_view.rs`.

To start a task from another screen, call `App::open_task` with a list of `Subject`. All must be work items, or all must be pull requests.

## Rules

These keep the app inside the terms of Anthropic. They were read on 2026-12-31.

1. The user confirms each start in the dialog. No schedule, no automatic start, no retry.
2. The task is the first prompt: `claude "<prompt>"`. It names each item by its link, not its title, because other people write the titles. The user can read the whole prompt in the dialog.
3. XTStack never answers the agent and never sends it a second text.
4. XTStack does not touch the sign-in, the tokens or the traffic of the agent. It runs the `claude` that the user installed.
5. XTStack reads only the state that the agent reports to the terminal, not its text.
6. At most 3 runs are open (`MAX_OPEN`).
7. No Claude name or logo in the name of a feature or a bot.

Why: the [Consumer Terms](https://www.anthropic.com/legal/consumer-terms) do not allow access "through automated or non-human means" unless Anthropic permits it. Anthropic documents [`claude "query"`](https://code.claude.com/docs/en/cli-reference) to start an interactive session with a first prompt. The tracker runs that command once for each start that the user confirms. This is our reading and not a statement of Anthropic. The [legal page](https://code.claude.com/docs/en/legal-and-compliance) has conditions for products that run Claude Code. Ask Anthropic before you give this feature to other people.

## How it works

| Step | Source |
|---|---|
| Open | `rex new <kind>-<id> --cwd <folder> -- claude "<prompt>"`, one session for all items or one for each. A question about folder trust comes first, and the user answers it in Rex |
| State | `rex block call program_status` and `process`, every 3 s, or 10 s when another window has the focus |
| Step | `<temp folder>/xt-rules-marks/<id>-*.json`, which xt-build writes. Only for a run with one work item, and only when the agent uses xt-build |
| Show | `open -a Rex` and the client action `session.select`, which needs Remote Control in Rex |

A run leaves the list when its session in Rex is closed. The runs are in `task-runs.json` in the data folder.

## Herdr and Sheprd

Not supported yet. Both use `herdr-core` (`hc`), which reports the same states. `hc run` can start `claude "<prompt>"` in the same way.
