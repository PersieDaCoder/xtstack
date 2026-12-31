# UI migration: the sidebar, board and repository design

The app was native Rune before this change, so no platform code moved. This change replaces the visual layer ("Night Ascent") and adds two screens. No command, saved setting, request to Azure DevOps or existing shortcut was removed.

## Modules

| Brief | File in `crates/xtstack-ui/src` |
|---|---|
| `ui/theme.rs` | `widgets/design_tokens.rs` (radii, dots, roles), `widgets/theme_palettes.rs`, `widgets/type_styles.rs`, `widgets/theme_fonts.rs` |
| `ui/window.rs` | `shell/window_view.rs`; the title bar and backdrop are in `crates/xtstack-app/src/main.rs` (`framed`) |
| `ui/bot_icons.rs` | `widgets/bot_icons.rs` |
| `ui/sidebar.rs` | `shell/sidebar_view.rs` |
| `ui/board_canvas.rs` | `board/board_canvas.rs`, `board/connector_lines.rs`, `board/board_view.rs`, `board/board_state.rs` |
| `ui/cards_and_repos.rs` | `board/decision_cards_view.rs`, `pull_requests/repo_list_view.rs` |

The files keep the feature folders of the repository, because `repo_structure_tests` needs unique file names.

## Changed UI hooks

| Before | Now |
|---|---|
| `rail(s, k)` in `window_view.rs` | `sidebar(s, k, window, backing, lights)` in `sidebar_view.rs` |
| `App::rail_w()` | `App::rail_w(window)`: 240 open, 48 closed. It was 144 open |
| Sidebar opens at each window width | It opens from 1200 pt. A narrower window shows the 48 pt rail and has no expand button |
| 2 px marker rule on the active rail entry | Fill of 6% ink (10% on dark), radius 8, `a11y_selected` |
| `Collapse` and `Settings` text rows (`sidebar-toggle`, `settings-open`) | Icon buttons at the bottom of the sidebar. Same keys and labels |
| `pill_exact(..)` | `pill(..)`. Captions are not changed to uppercase now |
| Saira, Host Grotesk, Martian Mono | System sans for text, bundled JetBrains Mono for data. Inter and IBM Plex stay as choices |
| Square avatars, 0 and 2 px corners | Round avatars; radii 12 (cards, tables, dialogs, menus), 8 (fields, pickers, tabs, rows, boxes in a card), 6 (chips), 4 (checkboxes, text highlights), 999 (pills). Square: a line on one side, a pane or bar at the window edge, diff lines |
| Native title bar | The app draws a 48 pt band; the empty part moves the window |
| Default widths under 1500 pt: preview 420, saved queries 240, Home side 440 | 360, 220 and 380. Saved widths of the user stay |
| Delete button in the preview from 400 pt | From 360 pt. Below that it is in the More menu, as before |
| Missing plan table keeps Type first | Type drops first, so the names of the empty fields stay |

These keys did not change: `rail`, `brand`, `rail-home`, `rail-work`, `rail-prs`, `rail-sprint`, `rail-query`, `sidebar-toggle`, `settings-open`.

## New hooks

- Screens: `Screen::Board` (Cmd+6, `rail-board`) and `Screen::Repos` (Cmd+7, `rail-repos`). Both are in the command palette and in `xtstack gui show board` and `xtstack gui show repos`.
- Screen: `Screen::Runs` (Cmd+8, `rail-runs`), also in the command palette and in `xtstack gui show runs`. Rules: `docs/run-tracker.md`.
- Selection: `box-*` and `box-all` select rows in the tables of Work, Sprint, Query and PRs. The bar `marks` has `marks-clear`, `marks-change` (work items) and `marks-run` (Start task or Resolve).
- Tasks: `marks-run` and `task-open` (work item and pull request) open the dialog `task`. Keys: `task-kind`, `task-build-feature`, `task-fix-bug`, `task-refactor`, `task-subjects`, `task-sessions`, `task-one`, `task-each`, `task-extra`, `task-prompt-toggle`, `task-confirm`, `task-cancel`.
- Runs keys: `run-list`, `run-show-*`, `run-item-*`, `run-remove-*`, `bot-run-*`. Settings keys: `settings-runs`, `runs-rex`, `runs-herdr`, `runs-claude`, `runs-codex`, `runs-folder`.
- Sidebar keys: `sidebar-user`, `sidebar-search`, `side-project-*`, `pinned-*`, `sidebar-accounts`, `sidebar-keys`.
- Board keys: `board-canvas`, `node-*`, `decision-*`, `look-*`, `decide-*`, `board-in`, `board-out`, `board-fit`.
- `App.base`: the screen that Back shows after Home or Board opened an item or a pull request.
- `App.approve_due`: Approve opens the pull request, selects the vote and opens the submit dialog. Nothing is sent before the user confirms.

## Names in the sidebar and on the board

The Skills group of the sidebar is off: `SHOW_SKILLS` in `shell/sidebar_view.rs`. The Bots group shows only runs of tasks (`docs/run-tracker.md`). The mascots on the board and its decision cards are queues of Home, not agents: To review, To answer, Blocked, Ready to merge, In review, Still open, Plan gaps, Item news. The slash commands on the board are commands of the app. Pinned shows work items with changes that are not sent. The labels `hers`, `our pick` and `she named it` of the reference have no data in Azure DevOps; the repository list shows `to review`, `yours` and `in conflict`.

## Platform

- macOS: `SystemMaterial::Sidebar` behind the gradient at 55%.
- Windows 11: Mica behind the gradient at 55%. When Mica is not active, the gradient is solid.
- Linux: solid gradient.
