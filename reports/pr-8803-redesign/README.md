# PR 8803 review screen — Night Ascent redesign

**Live PR:** [varkeyeducation / Product Development / TMRW-XP-POC #8803](https://dev.azure.com/varkeyeducation/Product%20Development/_git/TMRW-XP-POC/pullrequest/8803)

**Deliverables:** [interactive prototype](prototype.html) · [screenshots](shots/) · [v1 audit and first prototype](before-vibe/README-v1.md) · [Opus and Fable critiques](critiques/)

**Direction:** keep the first prototype's information architecture, replace its generic dark-SaaS skin with the grammar of XionTech's **Night Ascent** — Saira 125% display voice, Host Grotesk prose, Martian Mono machine labels, flat Night fields, 1px hairlines, 2px chips, pill controls, and amber reserved for **you / now / new**.

The first redesign fixed what the screen *did*. This pass makes it feel like XionTech. **Phase 1 is now implemented in the Rune app** — the XT rail mark and rule, the Saira route tag + title header, underline page tabs, Saira section heads, the hairline Overview layout, the Reviewers field and quiet secondary actions. The score ruler, the Checks/Details ledger, the Files workbench and the Activity timeline are still prototype-only; see [reports/rune-phase-1/README.md](../rune-phase-1/README.md). The two earlier app fixes — explicit reply-vs-comment hierarchy and no stray focus ring on first open — remain in the worktree and covered by tests.

---

## 1. The short version

| | Before this pass | After this pass |
|---|---|---|
| Surface | Rounded cards (12px) with soft borders and shadows | Flat Night / Night Band fields, square corners, 1px hairlines, no shadows or glass |
| Voice | Host Grotesk + tiny mono labels; Saira loaded but unused | Saira 125% route tag, headline, section heads and every figure; Host Grotesk prose; Martian Mono controls and data with a 10px floor |
| Amber | Warning colour on pending chips, automated badge, minor count, links, focus | **You / now / new**: route tag, active rule, selected file, score rider diamond, "you reviewed" diamond, new-since dot; hover fills and focus rings |
| Score | Conic donut ring | 25-tick survey ruler, Saira `24` figure, one amber rider diamond at 24% — no invented merge threshold |
| Status | Rounded pills | 2px mono chips; dot-matrix 8-dot spinner for pending, dot dash for N/A, dot check for resolved/closed |
| Rail | Three floating cards | One Night Band ledger with hairline-divided cells, sticky on the first screen |
| Read progress | Thin bar | 22 survey ticks that fill as files are marked read |
| Activity | Three tables | A review log: date rules, hairline commit rows, square push markers, an amber diamond for "you reviewed push 2", a beacon for push 3 |
| Icons / identity | Gradient "X" tile | Traced XT mark from the landing page; square Brand Navy avatars with Saira initials |

![Overview — Night Ascent, dark](shots/overview-dark.png)

---

## 2. What Opus 5.5 and Fable 5.1 said

I asked both models for a direct critique of the first prototype through Rex (`claude-opus-5-5`, `claude-fable-5-1`; prompts and full replies are in [critiques/](critiques/)). They inspected the screenshots, the prototype source and `DESIGN.md`.

**Round 1 diagnosis — both agreed:**

> "This is a well-structured, competent dark SaaS review screen that could ship under any brand. It uses XionTech's fonts and navy but not its grammar. Saira is loaded but never used, amber means 'warning', and the screen is built from rounded, shadowed cards with no dots, survey marks or light." — **Opus**

> "The prototype is a very good Linear-class dark review tool: correct hierarchy, honest density, nothing wrong. It is also anonymous. Swap the amber for violet and it is any 2025 dev tool." — **Fable**

**What they said would make it iconic** (the implementation follows this list):

1. **Kill the card, keep the field.** Square corners, 1px hairlines, no shadows; rail fields divided by rules, not floating cards. Buttons are pills; chips are 2px; everything else square.
2. **Saira needs to carry the building.** Section heads, the tree/rail/timeline heads, the route number and every figure. Use it for the PR title in mixed case (Opus), with a big Saira `#8803` route tag (Fable) — never uppercase a 60-character user title.
3. **Mono means machine, at 10px or more.** Tabs, controls, metadata, statuses, diffs. Bump all the 7.8–9.6px labels. Mono is never prose.
4. **Amber has to mean "you".** Pending checks take the neutral ink and a spinner; minor findings stay ink; Request changes is Error; "Automated review" loses the sparkle. Amber stays for the current position, what is new, and the action under the pointer.
5. **Give the page one survey reading.** Replace the donut with a reading that is true to the data. Opus proposed a ridge/readiness strip; Fable proposed a 72px altitude dial. The prototype uses a **25-tick survey ruler** with a Saira `24 / 100` figure and one amber rider diamond at 24% (25 ticks × 24% = 6 lit ticks, exact). It is more legible than a donut, more ownable than a bar, and invents no threshold. The same diamond marks "You reviewed push 2" on the Activity log — the rider is "you are here".
6. **Use the XT mark, flat avatars, survey ticks, dot-matrix status.** The rail carries the traced XT mark from the landing page; avatars are square Brand Navy with Saira initials; read progress is 22 ticks; pending is an 8-dot spinner.
7. **Leave the marketing apparatus outside.** Both explicitly warned against contour wallpaper behind text, particle mountains, glow around UI, giant type bands and climbing vocabulary in labels. I followed that: no contour backdrop, no gradient text, no shadows, no "summit" button. The mountain lives in the typography, the mark, the diamond and the tick marks — not as scenery behind the work.

**Where they disagreed, and the call I made:**

- **Title.** Fable wanted the title to stay Host Grotesk 22px with only `#8803` in Saira, arguing uppercase Saira hurts long titles. Opus wanted a mixed-case Saira 28px title (the footer headword `Xi·on·tech` is the precedent) with the `feat(graph-v2)` scope moved to a chip. **Chosen:** big Saira `#8803` + mixed-case Saira 34px title + scope chip in the meta row. Neither model gets exactly what it asked for; the result is readable, brand-forward, and the scope no longer taxes the headline.
- **Score.** Fable's 72px altitude dial vs. Opus's ridge strip. **Chosen:** the tick ruler and rider. A dial repeats the donut's circular metaphor; the ridge required fictional gate/threshold positions. The ruler is literal and ownable.
- **Hover letter-shuffle (Fable) and a dawn takeover on merge-ready (Opus).** Deferred. The letter shuffle is one gesture too many inside a working tool; the dawn takeover needs the real "all gates pass" state and a truthful data contract before it can be anything but decoration. Both are in the next-phase list below.

**Round 2 review of the implemented Night Ascent pass** is recorded in [critiques/opus-5.5-round-2.md](critiques/opus-5.5-round-2.md) and [critiques/fable-5.1-round-2.md](critiques/fable-5.1-round-2.md).

### Round 2: what changed after Opus and Fable saw the pass

Both reviewed the revised screenshots, their own round-1 critique, and the source. Verdicts:

> "The header now looks clearly XionTech: the Saira title, the XT mark, the mono chips and the dot spinners. A designer would stop at the header, then scroll past, because below the tabs the screen is still bordered boxes on Night Band." — **Opus**

> "The identity is now unmistakable. … A designer would look twice at the title row and at the Activity timeline. They would not yet look twice at the score." — **Fable**

**Implemented from round 2:**

- **Made the ruler carry its weight.** 25 ticks with taller major ticks every five; lit ticks are Snow on night (Brand Navy in daylight); only the 8px rider diamond is amber. It still has no invented threshold — see below. Opus: "Only the diamond stays amber"; Fable: "Make the ruler the signature."
- **Tightened the amber order.** Push 3's square is Snow, "New since your review" is Mist text with an amber dot, the score's lit ticks are Snow. Amber on night now belongs to: `#8803`, the active rule, the selected-file rule, the score diamond, the "you reviewed" diamond, the new-since dot, focus and hover states. Fable called the amber route tag + mixed-case Saira title the row that carries 60% of the voice; Opus argued the route tag should be Mist. **I kept `#8803` amber** — it is the current PR marker, it stays far under the 5% viewport budget, and it is the single strongest identity cue in the header.
- **Removed green from the chrome.** Green now survives only where it is semantic data: diff additions, `+` stats, and the tiny approve dots in the vote UI. Open is a Snow outline chip in dark (Brand Navy outline in daylight), 4 of 4 covered / Resolved / Closed are neutral chips, 0 Critical is Mist, and the synced dot is Limb blue.
- **Let the screen stop shouting.** Tabs, the primary CTA, chips, data and code remain Martian Mono; secondary controls — Edit, Add, disclosures, Comment / Review changes, Mark read, Unified/Split, the vote selector and all menu items — return to Host Grotesk sentence case. This is an app-level adaptation of DESIGN.md's mono-button rule, not a rejection of it.
- **Uppercase mono labels consistently.** `REQUIRED`, `REPOSITORY`, `QUEUED`, `17 DEC, 15:24`, `0 DRAFT COMMENTS`, `9 OF 22`; branch names, file paths and SHAs keep their case.
- **Readable disabled state.** The disabled Submit review pill is now an outline pill with Dim text and the `⌘↵` hint, instead of a 45%-opacity grey fill. Both critics flagged the light-theme contrast. Daylight screenshots were also re-shot after the 0.4s colour crossfade finished — Opus correctly spotted that the earlier light shots had caught buttons mid-transition.
- **Flattened the full review.** No box inside a box: findings sit on a hairline list with a 2px left severity rule (Error for Major, neutral for the rest).
- **Smaller fixes from the review:** branch and scope chips ellipsize properly at narrow widths; split-view code wraps instead of clipping, and the add/delete gutter spans wrapped lines; each evidence preview is stamped `PREVIEW · n IMAGES`; the duplicate sync line is gone (top bar owns sync, tab row owns last activity).

**Declined, with reasons:**

- **A threshold tick at 70 (Fable) or 80 (Opus).** The PR payload and the product model contain no numeric merge threshold; the review only says "Below merge threshold". Drawing a labelled tick at 70 or 80 would fabricate policy. The ruler stays 0–100 and says the threshold in words. This is the first thing to add once the real number is defined — it is the single biggest remaining upgrade to the score.
- **Dropping `(47103)` from the title.** It is part of the real PR title. The prototype can move the scope to a chip; it should not edit the author's title for layout.
- **Removing every remaining field border / turning the rail into a full-bleed Night Band column (Opus).** I kept thread fields and the ledger edge for grouping in a dense tool; the v2 changes (open description, flat fixed rail, flattened findings, hairline lists) already cut most of the boxiness. A full-bleed rail band is worth trying when the Rune layout allows it.
- **The merge-ready dawn state.** Both rounds name it as the payoff. It needs the real all-gates-pass state first; the prototype deliberately shows the resting night.
- **Header compaction on scroll and diff gutter index ticks.** Right for the Rune build, not simulated here.

**The bar both critics set** stays the north star: Fable — "the best PR review screen I have seen would let me read the verdict, the threshold distance, and what changed since my last look from the ruler and the timeline alone, before I read a single word." Opus — "at 24 the screen should read as night with one amber diamond far below a Snow merge tick, and at 100 the dawn should rise, so the PR's state becomes the brand moment." The overhauled score ruler, the "you reviewed push 2" diamond, and the new-since marker are the first half of that; the real threshold and the dawn are the second.


---

## 3. How DESIGN.md maps onto the app

The landing page is a scroll story; the PR screen is a working instrument. I took the grammar, not the scenes.

| DESIGN.md | PR screen translation |
|---|---|
| **Night** `#030813`, **Night Band** `#07101F`, **Brand Navy** `#103060`, **Snow**, **Mist**, **Dim Night**, **Glacier**, **Limb**, **Xion Amber** `#F8C000`, **Error** `#FF9A7A` | The dark palette is the landing palette. Fields sit on Night or Night Band. Green leaves the chrome: it survives only for diff additions, `+` stats and the tiny approve dots; errors stay Error. The icon rail stays Night in both themes. |
| **Saira** at 125% width, uppercase for display; **Host Grotesk** prose; **Martian Mono** controls and data; uppercase never for prose | `#8803` route tag, PR title in mixed case, section and rail heads, tree/timeline heads, and every figure (`24`, `4`, `5`, `0`, `21/21`, `22`). Prose, comments and findings are Host Grotesk. Tabs, the primary CTA, chips, labels, times, paths, file stats and code are Martian Mono, 10px minimum. Secondary controls and menus use Host Grotesk sentence case at app density, so the screen does not shout like a terminal; filenames and branch names are never uppercased. |
| **Flat surfaces, 1px hairlines, no shadows, no glass, no gradient text** | Fields are square with `rgba(255,255,255,.12)` hairlines; menus are raised Night Band fields on a stronger hairline; focus is a 2px outline; hover is an amber fill or a cell tint. No blur, no shadows, no halo. |
| **Pills for controls, 2px chips, square for everything else** | `Comment`, `+ Comment`, `Review changes since…`, vote, `Mark read`, `Submit review` and segmented Unified/Split are pills. Open, pending, verdict, tags, branch chips, counts, metadata and evidence labels are 2px chips. Panels, inputs, code, tables and timeline are square. |
| **Amber Ration & No-Amber-On-Snow** | Dark: amber is `#8803`, the active rail marker, the active tab rule, the selected-file rule, the score's rider diamond, the "you reviewed" diamond, the new-since dot, and pointer/focus responses. Lit ruler ticks are Snow. Daylight: amber **text and rules disappear** (`#8803`, tab rule, rider and links all turn Brand Navy); amber appears only as a hover fill carrying Navy Ink and as tiny vote dots. |
| **Dot matrix / survey marks** | The XT mark in the rail; 8-dot spinner for every queued check; dot dash for N/A; dot check for Resolved/Closed; 22 read ticks; the rider diamond is the only rotated shape. Structural icons stay crisp line icons (at 14px, 13×13 dot icons turn to mush — both critics warned). |
| **Motion answers a gesture** | `0.4s cubic-bezier(.445,.05,.55,.95)` for hovers and state colour; `cubic-bezier(.16,1,.3,1)` for the active rule growing; a one-time 0.75s rise for title, meta and chips; 8-dot spinner in `steps(8)`. No looping decoration. `prefers-reduced-motion` removes everything. |
| **Plain words, no eyebrows, no climbing jargon** | Labels stay business words: Description, Conversation, Checks, Files, Activity, "Below merge threshold", "Review changes since…". The mountain is the picture — mark, diamond, tip of the compass — not the copy. |
| **No placeholders posing as facts** | The evidence previews carry a `PREVIEW` stamp and a note; the live thread's real counts (7 images, 2 logs across 4 AC groups) are shown. No fake "merge ready" state and no invented merge threshold. |

**Theme relationship.** Daylight follows the landing's daylight side: Snow header, Ice canvas, white fields, Navy Ink text, Brand Navy controls, no amber on light. The icon rail stays Night in both themes as the constant brand anchor — the one place the landing's night never leaves.

![Overview — daylight](shots/overview-light.png)

---

## 4. What the redesign now looks like

### 4.1 Overview

- **Header.** Breadcrumb and actions share a quiet utility row. Beneath it: a large amber route tag `#8803`, the PR title in mixed-case Saira (34px), then one mono meta line: author, opened date, `feat(graph-v2)` scope chip, branch → target, `22 FILES +847 −72`. Neutral `Open` and `3 checks pending` chips sit beside the actions; they read as status, not as calls to action.
- **Tabs.** `OVERVIEW`, `FILES · 22`, `ACTIVITY · 3` in mono 11px with a 2px active rule that grows from the start. `LAST ACTIVITY 18 DEC, 09:21` is machine text on the right, at 10px. Sync state lives only in the top bar.
- **Description.** No card. The open description is 15px Host Grotesk on Night, separated from the next section by a hairline. Work item, acceptance evidence, AC chips and the folded full description stay; `3,942 chars · 4 attachments` is mono microcopy.
- **Conversation.** Each thread is a Night Band field. The automated review's root header says `Automated review · opened this thread`; the reply sits in a tinted band below a left rule, under a `1 reply` heading, with `Replied` on the reply header and `Resolved` on the right. A same-author reply is unmistakably a reply.
- **Review summary.** The whole review is now scannable above the fold:
  - `REVIEW SCORE` label, Saira `24` `/ 100`, a 25-tick survey ruler with majors every five ticks and a single amber rider diamond at 24% (lit ticks are Snow in dark, Navy in daylight), `0` and `100` ends.
  - Four Saira figures in hairline cells: **4** Major (Error), **5** Minor (Snow), **0** Critical (Mist), **21/21** Files reviewed.
  - `Below merge threshold · 9 findings` in mono micro.
  - `4 blockers` quote on a 2px Error rule, with the full review one click away: findings on a flat hairline list with a left severity rule, code and all.
- **Evidence.** The overflow thread is folded to a summary with `4 AC groups`, `7 images`, `2 logs`; expanded, it becomes a 2×2 contact sheet of schematic previews with counts per group. Full-size attachments stay in Azure DevOps. *(The previews are illustrative in this prototype; real attachments are not embedded.)*
- **Composer.** A flat Night Band field, hairline-bottom input, pill `Comment` button; posting creates a root comment with a `Draft` chip and enables Submit. The composer is also reachable from `0 draft comments` in the review bar.
- **Right rail.** One sticky Night Band ledger: Checks (with dot-matrix pending spinners, N/A dash, external link), Reviewers (square avatar, Required chip, live vote state), Details (the branch, commit count, contributor, linked items). At 1600×1000 the whole ledger fits without an inner scrollbar; below roughly 900px tall it scrolls inside itself.

![Conversation — reply hierarchy and evidence](shots/overview-conversation.png)

![Review opened in place](shots/overview-review-expanded.png)

### 4.2 Files

- **One toolbar.** `COMPARE · ALL CHANGES → PUSH 3 OF 3 · ↺ CHANGES SINCE MY LAST COMMENT`; selects are flat underline fields, the since-last-comment control is an outline pill. Unified/Split is a single pill segmented control; active is Snow on Night (Brand Navy on daylight).
- **File tree.** 316px field on the inset Night colour: `FILES 22`, `0 OF 22 READ`, 22 read ticks, flat filter field, square `UNREAD` filter, grouped paths (`src/api/v2/ids` 6, `src/services` 16). File rows use Host Grotesk names, mono stats, 2px square read markers and an amber 2px selected rule. Everything is on one hairline grid.
- **Diff header.** Directory in mono, filename in Host Grotesk, `Modified`/`Added` chip, `+26 −3`, position, previous/next, `Mark read` pill, overflow. No duplicated title.
- **Code.** Martian Mono 11px/20px with line numbers at 10px, hairline hunk rows, muted green/red surfaces, a 2px line edge, and syntax tokens drawn from the landing palette (Limb blue keywords, amber-pale strings, salmon numbers, Dim italic comments). Hovering a row reveals a `+` line affordance (focusable by keyboard) that fills amber on hover. Long split-view lines wrap rather than silently clipping.
- **Read state.** Marking a file read fills its 2px marker, lights one tick, updates `n OF 22 READ` and the selected row, and syncs both views.

![Files — unified, dark](shots/files-dark.png)

![Files — split, dark](shots/files-split-dark.png)

![Files — daylight](shots/files-light.png)

### 4.3 Activity

- **Timeline as a survey log.** `TIMELINE · 3 PUSHES · 6 COMMITS · 1 REVIEW` with a pill to `REVIEW CHANGES SINCE 18 DEC, 08:42`.
- Dates are 12px Saira headings with a square and a full-width rule. Pushes are square markers, push titles in Saira, commit rows in hairline lists (SHA in Limb blue, message in Host Grotesk, author on the right).
- **You reviewed push 2** is marked with the 14px amber rider diamond on the rule — the same mark as the score ruler, so "you are here" carries across the app. Push 3 is a Snow beacon, and `NEW SINCE YOUR REVIEW` is Mist text with an amber dot; the review diamond is the one amber marker on the log. `View in conversation` jumps back to the review.
- Right rail repeats the Checks & policies ledger and Reviewers, so the timeline has its context beside it.

![Activity — dark](shots/activity-dark.png)

![Activity — daylight](shots/activity-light.png)

### 4.4 Review bar

One bar, one job: **Your review**. It holds the avatar, `YOUR REVIEW` label, a pill vote selector (No vote / Approve / Approve with suggestions / Waiting / Reject), `0 draft comments`, a contextual hint that always matches what Submit will do, and the single primary `SUBMIT REVIEW` pill with `⌘↵`. Submit is enabled by a vote **or** a draft comment, never both required; the hint and rail reviewer state follow your choice. When there is nothing to submit, the CTA is an outline pill with Dim text rather than a grey fill. The vote menu is a flat Night Band field with a hairline; hover fills amber and flips text to Navy Ink.

### 4.5 Daylight and narrow widths

Daylight is not an inverted dark mode: the header becomes Snow, the canvas Ice, fields white, text Navy Ink, headings still Saira, links/rules Brand Navy, and no amber touches text or rules. The rail stays Night. The prototype exposes a theme button in the header (and `?theme=light`); theme colours crossfade over 0.4s, and the light screenshots here were taken after that crossfade settles.

Responsive checks at 1600, 1440, 1280, 1180, 980, 760 and 520: no horizontal document overflow; title wraps to two lines at 980; badges and actions stay in one row at 1180 and wrap cleanly below 760; the rail stacks below the main column under 980 and scrolls inside itself when sticky above that; Files hides the tree under 760 so the diff gets the full width; the toolbar wraps to two rows below 760.

![Overview at 1180×900](shots/overview-narrow.png)

---

## 5. Try the prototype

Open [prototype.html](prototype.html) in a browser (all fonts and data are local; no network calls). `reports/pr-8803-redesign/` is self-contained.

- **Tabs:** Overview, Files, Activity. The active rule grows from the start.
- **Theme:** sun/moon button in the header; `?theme=light`, `?theme=dark`.
- **Overview:** Show/Hide full description, Read/Hide full review, evidence expand/collapse, View 4 screenshots, comment (root draft), `0 draft comments` focuses the composer, Vote menu, Submit review.
- **Files:** 22 real files and their real diffs; search; Unread filter; group collapse; mark read from tree checkbox, row action, or Mark read button; previous/next; Unified/Split; hover a line for the `+` affordance.
- **Activity:** `Review changes since 18 Dec, 08:42` opens Files; `View in conversation` returns to the review thread.
- **Deep links:** `?tab=files`, `?review=open`, `?evidence=open`, `?description=open`, `?file=src/services/birthday/birthday.v2.ts`.

**Checks run:** 40/40 prototype interaction checks pass (theme, vote, menu, comment draft, submit gating, labels, tick counts, read state, search, unread filter, split wrapping, URL state, no console errors). Transcript: [checks.txt](checks.txt).

**What is real vs. schematic:**

- Real: PR title, branches, 22 files, +847/−72, checks, reviewers, all 22 diffs, description summary and full copy, review score/verdict/severity counts/blockers/findings/reply, evidence thread counts and AC grouping, pushes, commits and review timestamps.
- Schematic: evidence thumbnails (the four contact-sheet previews are CSS-drawn; the live images and logs are not embedded), avatars (initials, no photos), and all actions (no network writes).
- The live read on 29 Dec 2026 found the evidence thread holds **7 images + 2 logs** across AC1–AC4. Earlier notes said 8 images; the prototype and this report use the corrected count.

---

## 6. To make this the best PR review screen in the world

The prototype is now a coherent, ownable direction. What separates it from a true category-defining product is mostly execution in the real app and a few deliberate moments:

1. **Ship the system in Rune, not just the picture.** Define the tokens once (Night, Night Band, Brand Navy, Glacier, Snow/Mist/Dim, Amber; Saira 125% display scale; Martian Mono 10px floor; square fields, 2px chips, pill controls; 1px hairline). Apply to PR detail first, then Inbox, Work, Sprint so the identity is the app's, not one screen's.
2. **Put the real merge threshold on the ruler — then build the dawn.** Both critics asked for a labelled threshold (Fable 70, Opus 80); the live data does not contain one, so the prototype deliberately has none. Define the rule in the product model, draw a Snow tick labelled `MERGE`, and when every gate passes let a narrow dawn limb (Night → Limb Deep → Glacier → pale Ice with a 42% amber sun line) rise once **under** the header and stay as a calm horizon. At 24 the screen should read as night with one amber diamond far below a Snow merge tick; at 100 the dawn rises. That is the landing's story becoming the product's state.
3. **Compact the header on scroll.** At 1600×1000 the title block is 223px before the body, and a 90-character title will wrap. On scroll, collapse title, status and tabs into one 52–56px bar with the `#8803` route tag, a single-line title and the review CTA. This is the main structural upgrade Fable asked for and the one that will matter most on laptops.
4. **Make keyboard flow a visible craft.** `J/K` between files, `M` mark read, `U` unread, `V` vote, `C` comment, `/` search, `⌘↵` submit; show the shortcut tokens in the pills as Martian Mono keycaps. The review bar already carries `⌘↵`; the rest is the same idea.
5. **Real evidence at a glance.** When attachments are available to the client, render real thumbnails in the contact-sheet grid with a click-to-zoom overlay that shows the before/after pair. Keep the labelled fallback for expired attachments; never let a fabricated preview look like a screenshot.
6. **One choreographed transition.** Switching theme to daylight could pass through a 400ms dawn limb instead of a hard cut (Dawn Rule). Respect reduced motion; keep it under half a second. Optional, and better once the rest is in place.
7. **Polish the hard cases.** Arbitrary PR titles (no conventional-commit prefix, very long titles, non-Latin scripts), 0-file and 500-file PRs, long branch names, missing attachments, empty conversations, screenshot-heavy descriptions, very long findings, and 900px-tall laptop screens where the rail needs its own scroll. Add diff-gutter index ticks (Fable's Move 4) and a full-bleed rail band once the layout can carry it. The prototype covers several; real data will cover the rest.
8. **Accessibility and contrast audit in Rune.** Verify the amber-on-night pairs, the daylight no-amber rule, focus order in the ledger and vote menu, live regions for drafts/submit, `aria-expanded` on every disclosure, and reduced motion. The prototype's semantic buttons and labels are a starting point, not a compliance certificate.

**Decisions I would want before Phase 1:**

- Is the Saira *mixed-case* title the long-term PR title treatment, or should PR titles stay Host Grotesk and leave Saira only for `#8803`, sections and figures? (The prototype is the hybrid; the real app has to support arbitrary titles, so this is a core design decision.)
- Should the rail stay Night in daylight, or turn light like the rest? (I recommend keeping it Night — it is the brand anchor.)
- The score ruler assumes a 0–100 review score exists in the model. If the score is only ever a comment field, should the reading be a different data set (e.g. blockers vs resolved threads)?
- Do we have a real merge threshold to show, or keep "below merge threshold" as copy until the rule exists?
- Evidence thumbnails: fetch authenticated attachments client-side, or keep a summary until the user opens Azure DevOps?

**If you only do three things next:** (1) land the token/type/shape system in Rune, (2) build the score ruler + review-bar gating, (3) make the rail a sticky ledger. Those three carry most of the feeling.

---

## 7. Implementation notes for the Rune app (what is not done yet)

The prototype is HTML/CSS/JS for speed and fidelity. The app is Rune; translating this means adding a small set of primitives, not copying CSS:

- **Type:** a `display()`/`figure()` helper using Saira at 125% width; `mono()` for labels/controls with 10px floor; `prose()` Host Grotesk. Add Saira to the loaded font set; it already ships in `assets/fonts` and is copied into this report's `fonts/`.
- **Tokens:** add Night/Band, Brand Navy, Amber/Amber Hi, Glacier/Limb, Mist/Dim Night, hairlines, semantic error/success, and a light theme map in `theme.rs`; route amber through `tone` with a rule that it never becomes text on light.
- **Shapes:** a `field()` container (square, 1px hairline, optional Night Band fill), `chip()` (2px), existing pill controls (999px), hairline row groups, and the ledger cell layout.
- **Signature components:** `score_ruler()` (25 ticks, rider, Saira figure), `timeline_day`/`timeline_marker` (square, beacon, diamond), `read_ticks()` (22), `dot_spinner()` (8 dots), `dot_check`/`dot_dash` status glyphs, and the XT mark SVG in the rail.
- **Keep the two fixes from last pass:** [review.rs](../../crates/xtstack-ui/src/review.rs) thread cards/nesting and [app.rs](../../crates/xtstack-ui/src/app.rs) `focus_screen` ring behaviour. Their tests are [feedback_021.rs](../../crates/xtstack-ui/tests/feedback_021.rs) (7) and [feedback_022.rs](../../crates/xtstack-ui/tests/feedback_022.rs) (4).
- **Do not** regress the accepted PR review flows: `pr-comments`, `pr-comments-head`, `thread-{id}`, `reply-{id}`, `feedback_016`, `layout_014`, `flows`, `pulls`. The v1 audit's layout/test map is preserved in [before-vibe/README-v1.md](before-vibe/README-v1.md).
- **Phasing:** Phase 0 (done last pass): reply hierarchy + focus ring. Phase 1: tokens, type, fields/chips/pills, XT rail, review bar skeleton, ledger rail. Phase 2: Overview content — ruler/rider, reply styling, evidence counts/summary, description open + evidence strip. Phase 3: Files workbench — ticks, tree fields, diff header, syntax, split wrap, line `+`. Phase 4: Activity log. Phase 5: motion, keyboard map, daylight, accessibility audit. The prototype now specifies the full Phase 1–4 look.

**Status of the app in this worktree:** Phase 1 (rail, header/title/tabs, section voice, Reviewers field, quiet secondary actions) is implemented in Rune and verified — see [reports/rune-phase-1/README.md](../rune-phase-1/README.md) for screenshots, Opus 5.6's review, the file list and the 7 new tests. `cargo test --workspace --no-fail-fast` passes (548 tests, exit 0). Phases 2–5 listed on this page remain to be built; nothing is committed.

---

## 8. Files in this folder

| File | What it is |
|---|---|
| [prototype.html](prototype.html) · [prototype.css](prototype.css) · [prototype.js](prototype.js) · [files-data.js](files-data.js) | Self-contained interactive prototype. Real hidden-pane fonts in [fonts/](fonts/). |
| [shots/overview-dark.png](shots/overview-dark.png) | Night Ascent Overview, 1600×1000 @2× |
| [shots/overview-light.png](shots/overview-light.png) | Daylight Overview (night rail, Ice canvas, Navy Ink) |
| [shots/overview-conversation.png](shots/overview-conversation.png) | Scrolled to Conversation: nested reply, `1 reply`, `Replied`, Resolved, Evidence thread |
| [shots/overview-review-expanded.png](shots/overview-review-expanded.png) | Full review expanded in place |
| [shots/overview-evidence-open.png](shots/overview-evidence-open.png) | Evidence contact sheet + schematic note |
| [shots/overview-description-open.png](shots/overview-description-open.png) | Full description, code block, acceptance criteria |
| [shots/files-dark.png](shots/files-dark.png) · [shots/files-light.png](shots/files-light.png) | Files workbench, unified, both themes |
| [shots/files-split-dark.png](shots/files-split-dark.png) | Split diff with wrapped long lines |
| [shots/activity-dark.png](shots/activity-dark.png) · [shots/activity-light.png](shots/activity-light.png) | Activity review log, both themes |
| [shots/overview-narrow.png](shots/overview-narrow.png) · [shots/files-narrow.png](shots/files-narrow.png) | 1180×900 Overview and 980×900 Files |
| [shots/overview-mobile.png](shots/overview-mobile.png) | 520×900 Overview — rail hidden, title and chips wrapped, review bar simplified |
| [shots/app-reply-thread-dark.png](shots/app-reply-thread-dark.png) | Real app after the reply hierarchy fix (from last pass; unchanged in this pass) |
| [before-vibe/](before-vibe/) | First prototype's screenshots, HTML/CSS/JS and full v1 audit README, kept for comparison |
| [critiques/opus-5.5.md](critiques/opus-5.5.md) · [critiques/fable-5.1.md](critiques/fable-5.1.md) | Round 1 full critiques, as returned through Rex |
| [critiques/opus-5.5-round-2.md](critiques/opus-5.5-round-2.md) · [critiques/fable-5.1-round-2.md](critiques/fable-5.1-round-2.md) | Round 2 review of the implemented Night Ascent pass |
| [critiques/prompt-…](critiques/) | The prompts sent to each model (rounds 1 and 2) |
| [checks.txt](checks.txt) | 40/40 interaction-check transcript |
| [before-live-overview.webp](before-live-overview.webp) · [before-live-files.webp](before-live-files.webp) | Captured from the live app before the first redesign |
| [before-focus-inbox.png](before-focus-inbox.png) · [after-focus-inbox.png](after-focus-inbox.png) | Focus-ring before/after from last pass |
| [before-demo-overview.png](before-demo-overview.png) | First audit's demo Overview |

**Outside this folder:** [reports/focus-ring/README.md](../focus-ring/README.md) (focus evidence, replay scripts), [crates/xtstack-ui/src/review.rs](../../crates/xtstack-ui/src/review.rs), [crates/xtstack-ui/tests/feedback_021.rs](../../crates/xtstack-ui/tests/feedback_021.rs), [crates/xtstack-ui/tests/feedback_022.rs](../../crates/xtstack-ui/tests/feedback_022.rs).

---

## 9. Verification and limits

- **App fixes from last pass:** reply-vs-comment hierarchy and focus-ring fix are in the worktree; the full workspace test suite passed (exit 0) after those changes. Tests: `feedback_021` 7/7, `feedback_022` 4/4, `feedback_016` 9/9, `flows` 37/37, `layout_014` 27/27, `layout` 19/19. No Rust code changed in this pass.
- **Prototype:** headless Chromium 131 at 1600×1000 for the main shots; responsive checks at 1180×900, 980×900, 760×860 and 520×900 report no horizontal overflow; at 1440×900 and 1280×800 the sticky rail scrolls internally rather than clipping. 40/40 interaction checks pass; no page or console errors. Fonts load from local `fonts/` (Host Grotesk, Martian Mono, Saira 125%). Light-theme screenshots wait out the 0.4s colour crossfade before capture.
- **Critiques:** round 1 and round 2 were requested through Rex using `claude-opus-5-5` and `claude-fable-5-1`. Full replies are copied verbatim (only CLI warning banners and a trivial preamble removed from Fable round 1). Round 2 ran in the recreated Rex session `pr-8803-night-ascent` after the environment reset closed the round-1 session; its two tabs are kept open for reading. Both rounds' outputs and prompts are preserved in this folder.
- **Not verified:** phases 2–5 in Rune (score ruler, ledger, Files workbench, Activity timeline), real evidence image rendering, live network actions from the prototype, screen-reader traversal, and contrast measurements in the dark/light themes beyond the automated `design` suite. The evidence thumbnails are schematic and labelled as such.
- **Date note:** the live PR payload was re-read on 29 Dec 2026 for evidence counts and attachment names; screenshots were regenerated on 29 Dec 2026 from the local prototype after the round-2 refinements.
