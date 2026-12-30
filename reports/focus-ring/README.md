# Stray focus ring on screen open — evidence

Headless `xtstack-gui` (1440×900, dark, demo data). The focus ring is Rune's theme ring
(2 px wide, 3 px offset, `marker` colour) around the focused table/list/Home row.

- `before/` — built from the code before the fix. The same `--scene` + click scripts show
  `focusVisible: true` in the tree.
- `after/` — rebuilt after the fix. The same scripts focus the same element, but
  `focusVisible: false` and the ring is gone.
- `trees/` — `--tree` dumps backing the table below (`focused` + `focusVisible`).
- `scripts/` — click/key scripts used with `--script ... --at mark:end`.
- `after/keyboard-cmd3-inbox.png` — Cmd+3 still shows the ring around the PR list, as intended.

## Pointer-opened screens (rail click)

| Screen | Script | Before (focus, ring) | After (focus, ring) | Snapshot |
| --- | --- | --- | --- | --- |
| PR list (Inbox) | `scripts/open_inbox.json` from `--scene work` | `table`, `focusVisible: true` | `table`, `focusVisible: false` | `before/pointer-inbox.png` → `after/pointer-inbox.png` |
| Work | `scripts/open_work.json` from `--scene inbox` | `table`, `focusVisible: true` | `table`, `focusVisible: false` | `before/pointer-work.png` → `after/pointer-work.png` |
| Home | `scripts/open_home.json` from `--scene work` | `row-pr-north-demo/503`, `focusVisible: true` | `row-pr-north-demo/503`, `focusVisible: false` | `before/pointer-home.png` → `after/pointer-home.png` |

## Startup Home

`--realtime --script scripts/wait.json` (runs `on_ready`, which calls `show(Screen::Home, tx)`):

- Before: `row-pr-north-demo/503`, `focusVisible: true` — `before/startup-home.png`
- After: `row-pr-north-demo/503`, `focusVisible: false` — `after/startup-home.png`

## Keyboard opens still show focus (after)

| Shortcut | Focused | `focusVisible` |
| --- | --- | --- |
| Cmd+1 → Home | `row-pr-north-demo/503` | `true` |
| Cmd+2 → Work | `table` | `true` |
| Cmd+3 → PR list | `table` | `true` |
| Cmd+4 → Sprint (no project) | `choose-project-0` | `true` |
| Cmd+5 → Query (no project) | `choose-project-0` | `true` |

## Reproduce

```sh
BIN=target/debug/xtstack-gui
# pointer-open the PR list from Work
$BIN --scene work --theme dark --size 1440x900 \
  --script reports/focus-ring/scripts/open_inbox.json --at mark:end \
  --tree /tmp/inbox.json --snap /tmp/inbox.png
# startup Home (on_ready)
$BIN --theme dark --size 1440x900 --realtime \
  --script reports/focus-ring/scripts/wait.json --at mark:end \
  --tree /tmp/home.json --snap /tmp/home.png
# Cmd+3 from Work
$BIN --scene work --theme dark --size 1440x900 \
  --script reports/focus-ring/scripts/cmd3.json --at mark:end \
  --tree /tmp/cmd3.json --snap /tmp/cmd3.png
```

The `before/` PNGs were captured from the pre-fix `target/debug/xtstack-gui` before the
source change; the `after/` PNGs and trees come from the rebuilt binary.
