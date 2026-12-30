# Themes and font families — research, design and verification

Date: 2026-12-30 · Status: implemented in the working tree

## 1. What was added

**Four theme families, each with a dark and a light palette:**

| Family | Dark variant | Light variant |
|---|---|---|
| **Night Ascent** (default) | Dark | Light |
| **Gruvbox** | Dark | Light |
| **Kanagawa** | Wave | Lotus |
| **Catppuccin** | Mocha | Latte |

**Four bundled font pairings** (display / text / data are chosen together):

| Pairing | Display | Text | Data |
|---|---|---|---|
| **Host + Martian** (default) | Saira | Host Grotesk | Martian Mono |
| **Inter + JetBrains** | Inter | Inter | JetBrains Mono |
| **IBM Plex** | IBM Plex Sans | IBM Plex Sans | IBM Plex Mono (400/500) |
| **System** | Platform UI font | Platform UI font | Platform monospace |

Everything is native Rust/Rune: no CSS pipeline, no webview, no JavaScript. Palettes are Rust
`Color` tokens and font styles are Rune `TextStyle` values; every alternate face is an OFL-licensed
WOFF2 bundled in `assets/fonts/` and registered once at startup.

Alternate font files are the Latin variable/static builds from Fontsource (served from jsDelivr):
Inter variable, JetBrains Mono variable, IBM Plex Sans variable, and IBM Plex Mono static 400 and
500. Their OFL texts (`OFL-inter.txt`, `OFL-jetbrains-mono.txt`, `OFL-ibm-plex-sans.txt`,
`OFL-ibm-plex-mono.txt`) come from the
[Google Fonts repository](https://github.com/google/fonts/tree/main/ofl) and sit beside the faces
in `assets/fonts/`.

## 2. Why these choices

The reference apps in this space separate **colour scheme** from **type pairing**:

- Catppuccin, Gruvbox and Kanagawa are community theme families with established dark/light
  variants (Latte/Mocha, Wave/Lotus and dark/light Gruvbox). Keeping the family separate from the
  mode lets every family work both ways, instead of forcing three extra "themes" that are only
  dark.
- Code editors and terminals let users pick a UI/monospace pairing independently of colour; the
  app follows that model. Display, text and data change together so headings, prose and numbers
  keep one voice rather than mixing a new body face with the old display face.

### Sources and palette decisions

- Gruvbox: [morhetz/gruvbox](https://github.com/morhetz/gruvbox), palette in
  [`colors/gruvbox.vim`](https://github.com/morhetz/gruvbox/blob/master/colors/gruvbox.vim).
- Kanagawa: [rebelot/kanagawa.nvim](https://github.com/rebelot/kanagawa.nvim), current colours in
  [`lua/kanagawa/colors.lua`](https://github.com/rebelot/kanagawa.nvim/blob/master/lua/kanagawa/colors.lua)
  and theme mapping in [`lua/kanagawa/themes.lua`](https://github.com/rebelot/kanagawa.nvim/blob/master/lua/kanagawa/themes.lua).
  The repo's README palette table lags the code; the implementation follows the code's ink
  scale.
- Catppuccin: [catppuccin/palette](https://github.com/catppuccin/palette/blob/main/palette.json)
  and the [style guide](https://github.com/catppuccin/catppuccin/blob/main/docs/style-guide.md).
- Contrast: [WCAG 2.1 1.4.3](https://www.w3.org/TR/WCAG21/#contrast-minimum) (4.5:1 for text) and
  [1.4.11](https://www.w3.org/TR/WCAG21/#non-text-contrast) (3:1 for non-text).

The palettes are **inspired by the official palettes and tuned for this app's surfaces**, not
transcribed verbatim. Several official accent colours do not reach 4.5:1 on their own canvas:
Gruvbox `#FB4934` is 4.29:1 on `#282828`; Kanagawa Lotus' `lotusInk1 #545464` only reaches 4.34:1
on the blue status pill, its official reds max out around 4.06:1, and its light blue fails on the
panel; Catppuccin Latte's official subtext/blue values are below 4.5:1 on Surface 0. Those values
were adjusted until all text pairs passed while keeping each family recognisable:

- Gruvbox Dark uses an accessible bright red (`#FF7A66`), warm ink/subtext steps and darker
  panel/float surfaces; Gruvbox Light uses the official light paper `#FBF1C7` with darkened
  accents and a near-white dialog.
- Kanagawa Wave uses a deep indigo canvas (`#1F1F28`), `#16161D` fields, cream ink and a blue
  marker; Wave's red is lifted slightly (`#FF6F7A`). Lotus uses warm paper `#F2ECBC`, darker ink
  `#4F4E5F`, a stronger blue `#3F5B8E` and red `#A92C3F` so status badges and links clear AA.
- Catppuccin Mocha keeps the official text/subtext hierarchy with darker panels and a tuned
  float; Latte deepens ink/subtext/accent colours for the light surfaces and borrows Mocha's
  yellow only for the dark Home hero marker.
- Night Ascent's existing tokens are unchanged. Its `on_navy` hero marker, `avatar` fills,
  primary hover/pressed fills and diff accent are now explicit Tone tokens instead of constants
  hard-coded in `parts.rs`/`glance.rs`, so alternate palettes flow through the Home hero, avatars
  and primary buttons as well.
- Diff grounds are tinted per palette. Added/removed tint shares are smaller for light palettes
  and for Latte/Mocha so ink, secondary and code text stay ≥4.5:1 on every added/removed ground.

## 3. UX

**Settings** keeps the existing compact rhythm and adds two blocks above Text size:

- **Theme** — four palette pills (`Night Ascent`, `Gruvbox`, `Kanagawa`, `Catppuccin`), then a
  mode row whose labels follow the family (`Dark` / `Light`, `Wave` / `Lotus`, `Mocha` / `Latte`)
  plus a four-swatch preview of canvas, panel, ink and marker. Picking a palette does **not**
  lock the mode: a fresh install keeps following the system dark/light setting until the user
  picks a mode.
- **Font family** — four pills (`Host + Martian`, `Inter + JetBrains`, `IBM Plex`, `System`) and
  a detail line naming the display, text and data faces. The detail line is itself set in the
  chosen body font, so it doubles as a live specimen. The rest of the app repaints behind the
  dialog on the same click; no restart is needed.
- **Text size**, **Tables**, **Notifications** and **Updates** keep their existing behaviour.
  Settings stays 600px wide and scrolls its body at small windows.

Theme family and font pairing are stored in `Settings` (`theme`, `font`); mode stays in
`Settings.dark` and still follows the system when unset. Old `settings.json` files load as Night
Ascent + Host + Martian. Choosing a palette or font calls `keep_settings()` immediately, and
restoring the app applies both before the first frame.

A compact four-swatch preview and the rendered detail line replace a separate "apply" or
"preview" step. No extra modal, no restart banner, no theme-specific settings screen.

## 4. Implementation

- **`theme.rs`**
  - `ThemeChoice` / `FontChoice` live in `xtstack-core/src/store.rs` and serialise as
    `night-ascent`, `gruvbox`, `kanagawa`, `catppuccin` and `host`, `inter`, `ibm-plex`, `system`.
  - `tone_for(theme, dark)` returns a `Tone` with the existing tokens plus explicit hero,
    avatar, primary hover/pressed, scrim and diff fields. `tone(dark)` keeps its old signature and
    resolves the active theme.
  - Typography tokens are functions (`body_style()`, `label_style()`, `screen_title_style()`, …)
    rather than constants. They resolve the active `FontChoice`; Saira's width variations are only
    applied for Host, and IBM Plex Mono's 500 face is addressed through the
    `IBM Plex Mono Medium, IBM Plex Mono` family list because its internal family name differs.
  - `view` wraps its build in `theme::with_appearance(theme, dark, font, …)`. A restore-on-drop
    guard means tests and callers outside the view continue to see the default Night Ascent/Dark
    tokens through `tone(dark)`.
  - `kit(dark)` caches 32 `Kit`s (4 themes × 4 pairings × 2 modes) lazily. `FontChoice` also sets
    Rune's default `Family::Sans`/`Family::Mono` slots via `tx.set_font_families` (from the font
    click handler and the poll sync) so Rune Kit controls that use the default slots follow the
    same pairing.
  - `diff_grounds_for` and `diff_look` use the palette's diff accent and tint shares.
- **`lib.rs`**: selects the active appearance around the full view build.
- **`glance.rs` / `parts.rs`**: Home hero, wait strip, chips, avatar fallback and primary button
  hover now read Tone fields instead of Night Ascent constants.
- **`settings.rs`**: palette and mode pills, swatch preview, font pills and detail line.
- **`app.rs`**: `set_palette`, `set_font_family`, runtime font-slot sync in the poll; `restore`
  resets the sync so the saved pairing is applied on the next tick.
- **`scenes.rs`**: new review scenes `settings-gruvbox`, `settings-kanagawa`,
  `settings-catppuccin`, `settings-inter`, `settings-ibm-plex`, `settings-system-font`,
  `work-gruvbox`, `work-inter` and `home-kanagawa`.

## 5. Verification

- `cargo test --workspace --offline --no-fail-fast`: **595 passed, 0 failed across 58 targets
  plus 3 doc-test targets, 0 warnings** ([tests.log](tests.log)); recorded after the last code
  change.
- **Palette gates** — `appearance::every_palette_keeps_text_legible_on_every_surface` checks 64
  contrast pairs per palette (512 total): ink/second/third/danger/active/code/marker on
  canvas/panel/lift/float/chosen, primary fill/hover/pressed, all Home hero tokens, avatar,
  and all seven diff grounds. Every pair is ≥4.5:1.
- **Rendered gates** — `appearance::all_themes_keep_rendered_text_contrast_safe` renders 18
  representative screens for all 8 theme/mode combinations and folds the real element fills to
  verify every non-disabled text run against its actual background. It caught one real issue:
  Kanagawa Lotus ink on the blue PR status tint was 4.34:1; the Lotus ink was darkened and the
  suite now passes.
- **Settings/persistence** — `appearance::settings_switches_theme_mode_and_font_live_and_persists`
  exercises palette clicks, mode clicks, mode labels, live font resolution, JSON round-trip and
  restore into a new `App` and a fresh page. `appearance::picking_a_palette_does_not_lock_the_system_mode`
  covers the default-follow-system rule. The core test covers old `settings.json` defaults.
- **Fonts/layout** — `appearance::font_presets_resolve_to_their_faces_and_fit_the_screens` checks
  resolved display/body/data families for all four pairings and checks overflow warnings on 12
  screens at 1440×900 plus five critical screens at 1100×640 and 125%; `fonts::every_family_registers`
  registers all eight bundled faces and prints their names.
- **Existing gates** — the `design` suite (contrast, amber, a11y audit, window containment) now
  runs the new scenes as well. `design::all_text_has_enough_contrast` was made theme-aware so
  alternate-palette scenes are checked against their own surfaces.
- **Full regression** — the complete UI and workspace suites are run after the last change; the
  final log is [tests.log](tests.log). Settings now scrolls: the update controls sit below Theme,
  Font family, Text size, Tables and Notifications, so the existing update tests click them
  through a `click_scrolled` helper that scrolls the control into view first, exactly as a user
  would. No behavioural assertion was removed.

### Screenshots

Default Settings (Night Ascent, Host + Martian, dark):

![Settings default](settings-default.png)

Gruvbox, Kanagawa and Catppuccin in Settings:

![Settings Gruvbox dark](settings-gruvbox-dark.png)
![Settings Kanagawa Lotus](settings-kanagawa-light.png)
![Settings Catppuccin Mocha](settings-catppuccin-dark.png)

Alternate fonts in Settings and on Work:

![Settings Inter + JetBrains](settings-inter.png)
![Settings IBM Plex](settings-ibm-plex.png)
![Settings System](settings-system.png)
![Work in Gruvbox dark](work-gruvbox-dark.png)
![Work in Inter](work-inter.png)

Home and Query under alternate palettes:

![Home in Kanagawa Wave](home-kanagawa-dark.png)
![Query in Gruvbox dark](query-gruvbox-dark.png)

## 6. Limits / next candidates

- Fonts are bundled Latin subsets (matching the existing three faces); non-Latin text falls back
  through Rune/system fallback, not a bundled CJK face. `System` depends on the platform's
  installed UI/monospace fonts, so its exact look differs by OS (by design).
- The pairing is a fixed three-role preset. A future step could split "Interface font" and
  "Code/data font" into separate controls if users want to mix pairs; keeping it one choice
  avoids a 16-way matrix and inconsistent heading/body combinations.
- No user-imported font files or per-theme accent overrides yet. The token layer is ready for
  both.
- The Home hero keeps a dark band in light themes, as branded Night Ascent does today; each
  palette supplies its own hero colour and foregrounds instead of inverting to a light band.
- High-contrast / forced-colours modes and reduced-transparency variants are outside this pass.
