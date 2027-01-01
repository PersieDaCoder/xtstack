# UI migration: the sidebar, board and repository design

The app was native Rune before this change, so no platform code moved. This change replaces the visual layer ("Night Ascent") and adds two screens. No command, saved setting, request to Azure DevOps or existing shortcut was removed.

## Modules

| Brief | File in `crates/xtstack-ui/src` |
|---|---|
| `ui/theme.rs` | In `crates/xtstack-kit/src`: `design_tokens.rs` (radii, dots, roles), `theme_palettes.rs`, `type_styles.rs`, `theme_fonts.rs` |
| `ui/window.rs` | `shell/window_view.rs`; the title bar and backdrop are in `crates/xtstack-app/src/main.rs` (`framed`) |
| `ui/bot_icons.rs` | `crates/xtstack-kit/src/bot_icons.rs` |
| `ui/sidebar.rs` | `shell/sidebar_view.rs` |
| `ui/board_canvas.rs` | `board/board_canvas.rs`, `crates/xtstack-kit/src/connector_lines.rs`, `board/board_view.rs`, `board/board_state.rs` |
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
| Project switcher in the title band | A strip of project tabs in `shell/project_tabs_view.rs`. The "+" button after the tabs opens the same searchable list. It keeps the key `project` and Cmd+P. Its label is `Open a project in a tab`; before it was `Project: ...` |
| `App::choose_project(id)` changes the project of all screens and drops the filters that do not fit | It goes to the tab of the project, or opens one. Each tab keeps its own screen, filters, searches, selection and open item or pull request |
| Cmd+W closes the window | On a project tab it closes the tab. On All projects it closes the window, as before |
| `App::reset_board`, `App::reset_queries` | `App::resume_board`, `App::resume_queries`: they keep what the tab already has |
| All screens are in the sidebar for each project | A screen that the service of the project does not have is not in the sidebar. Its shortcut shows a page that says why (`tab-gap`) |
| Raw `org` and "Azure DevOps" in texts | `place_name`, `org_name`, `item_name` and the name of the service of the tab |
| Native title bar | The app draws a 48 pt band; the empty part moves the window |
| Default widths under 1500 pt: preview 420, saved queries 240, Home side 440 | 360, 220 and 380. Saved widths of the user stay |
| Delete button in the preview from 400 pt | From 360 pt. Below that it is in the More menu, as before |
| Missing plan table keeps Type first | Type drops first, so the names of the empty fields stay |

These keys did not change: `rail`, `brand`, `rail-home`, `rail-work`, `rail-prs`, `rail-sprint`, `rail-query`, `sidebar-toggle`, `settings-open`.

## The UI package

All components are in `crates/xtstack-kit`. `xtstack-ui` and `xtstack-app` have no dependency on `rune-kit`: they take each control from the package. A component gets its data as arguments and does not know `App`. What it may ask of an app is in `hosts.rs` (`MenuHost`, `FaceHost`); `widgets/app_hosts.rs` implements both for `App`.

| Before, in `crates/xtstack-ui/src` | Now, in `crates/xtstack-kit/src` |
|---|---|
| `widgets/`: `theme`, `theme_palettes`, `theme_fonts`, `design_tokens`, `type_styles`, `icons`, `bot_icons`, `html_blocks`, `rich_text`, `controls`, `buttons` | The same file names |
| `board/connector_lines.rs` | `connector_lines.rs` |
| `rune_kit::…` in a screen | `base.rs`, for the controls without a wrapper |
| `Dialog::new`, the dialog body and its buttons | `surfaces::dialog`, `dialog_body`, `dialog_foot` |
| `TextInput::new`, `TextArea::new`, `check_line`, the closed face of a menu | `form_controls::text_input`, `text_area`, `check_line`, `menu_trigger` |
| `section` in `settings_view.rs` and in `item_detail_view.rs` | `surfaces::settings_section` and `surfaces::list_section` |
| `always_row` in `settings_tables_view.rs` | `rows::locked_row` |
| `Line`, `line`, `group`, `tool` in `sidebar_view.rs` | `rows::NavRow`, `rows::nav_row`, `rows::nav_group`, `buttons::nav_tool` |
| `syntax` in `pr_files_view.rs` | `theme::syntax_theme` |

**Charts.** `chart_plot.rs` has the axes, the legend, the colours and the accessible name. `bar_charts`, `line_charts`, `point_charts`, `grid_charts`, `round_charts`, `graph_charts`, `compare_charts`, `change_charts`, `matrix_charts` and `hierarchy_charts` draw the charts. `diagrams::diagram` draws Mermaid text with Rune, so `rune-kit` has the feature `mermaid`. The Canvas page shows each one by purpose: the list and the surface are in `demo/chart_canvas_view.rs`, the data in `demo/chart_examples.rs` and the Mermaid text in `demo/diagram_sources.rs`. Keys: `chart-list`, `chart-all`, `chart-group-N`, `chart-pick-N`, `chart-open-N`, `chart-canvas`, `chart-zoom-in`, `chart-zoom-out` and `chart-fit`. Scenes: `charts-trend`, `-parts`, `-spread`, `-relation`, `-flow`, `-structure`, `-time`, `-one` and `-all`.

Table, tab and split parts: `table_frame.rs`, `tab_chip.rs`, `split_layout.rs`.

**Components screen.** `Screen::Components` shows each component, live, with its name. Only the demo has it: the row `dev-components` under Developer in the sidebar, and the command palette. In live mode `App::go` refuses it. The files are `demo/components_*.rs` and `demo/component_*.rs`. Its scenes are `components-style`, `-text`, `-buttons`, `-marks`, `-forms`, `-menus`, `-rows`, `-surfaces`, `-tables`, `-files`, `-panes`, `-canvas`, `-icons` and `-dialog`.

When you add a component to the package, add it to this screen too. `tests/components_screen_tests.rs` fails until you do, and it also fails when an app uses `rune_kit`.

## New hooks

- Screens: `Screen::Board` (Cmd+6, `rail-board`) and `Screen::Repos` (Cmd+7, `rail-repos`). Both are in the command palette and in `xtstack gui show board` and `xtstack gui show repos`.
- Screen: `Screen::Runs` (Cmd+8, `rail-runs`), also in the command palette and in `xtstack gui show runs`. Rules: `docs/run-tracker.md`.
- Tabs: `project-tabs` (the list), `project-tabs-tab-N`, `project-tabs-close-N` and `project-tabs-scroll`. N is the place in the strip; 0 is All projects, which has no close button.
- Tab keys: Cmd+T opens the list of projects, Cmd+W closes the tab, Ctrl+Tab or Cmd+Shift+] goes to the next tab, Ctrl+Shift+Tab or Cmd+Shift+[ to the previous one. On a focused tab, Alt+Left and Alt+Right move it and Delete closes it. A tab also moves by drag, and a middle click closes it. The command palette has the same commands.
- Tab pages: `tab-waits` (no account gives the project now; `tab-accounts`, `tab-close`) and `tab-gap` (the service does not have this screen; `tab-gap-work`).
- Saved setting: `Settings.tabs` holds the open tabs, their order and the active one. A tab stays when its project is not loaded. What a tab shows (filters, selection) is kept only while the app runs.
- Scenes: `tabs`, `tabs-prs`, `tabs-home`, `tabs-item`, `tabs-sprint`, `tabs-many`, `tabs-picker`, `tabs-gap`, `tabs-waiting`. `demo/demo_services.rs` has the demo projects on GitHub, GitLab and Jira.
- Selection: `box-*` and `box-all` select rows in the tables of Work, Sprint, Query and PRs. The bar `marks` has `marks-clear`, `marks-change` (work items) and `marks-run` (Start task or Resolve).
- Tasks: `marks-run` and `task-open` (work item and pull request) open the dialog `task`. Keys: `task-kind`, `task-build-feature`, `task-fix-bug`, `task-refactor`, `task-subjects`, `task-sessions`, `task-one`, `task-each`, `task-extra`, `task-prompt-toggle`, `task-confirm`, `task-cancel`.
- Runs keys: `run-list`, `run-show-*`, `run-item-*`, `run-remove-*`, `bot-run-*`. Settings keys: `settings-runs`, `runs-rex`, `runs-herdr`, `runs-claude`, `runs-codex`, `runs-folder`.
- Multiplexers: `runs-multiplexer` holds `runs-terminal` (default), `runs-rex` and `runs-herdr`. One that is not installed is disabled, and `runs-multiplexer-note` says so. `runs-herdr` was always disabled before. No key was renamed or removed. `run-show-*` reads "Open Terminal", "Open in Rex" or "Open in Herdr" by the holder of the run, `runs-trouble` can have several lines, and the part "Rex sessions" of the dialog is "Sessions".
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