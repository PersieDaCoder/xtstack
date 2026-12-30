# PR 8803 review screen — UX audit, fixes, and redesign prototype

**Live PR:** [varkeyeducation / Product Development / TMRW-XP-POC #8803](https://dev.azure.com/varkeyeducation/Product%20Development/_git/TMRW-XP-POC/pullrequest/8803)

I opened PR 8803 in the live XTStack build, captured the real Overview and Files screens, read the live payload (description, review comments, threads, checks, pushes and all 22 diffs), and used that data to build an interactive redesign prototype.

Two concrete issues you raised are **fixed in the app in this pass**:

1. Replies and top-level comments are now unmistakable.
2. The stray focus border around screens on first open is gone.

The larger redesign is presented here as a working HTML prototype and image set so you can approve the direction before I restructure the Rune screens. Nothing in the larger layout has been applied to the app yet.

---

## TL;DR

PR 8803 is a data dump, not a review screen. The live Overview is **10,424 px tall** at 1702×1070. The description alone renders **3,471 px** tall; the automated review comment is **8,022 characters**, and all of it, plus the evidence screenshots, is expanded at once in one **~1,382 px-wide** column. The reviewer rail is only 252 px wide and scrolls away. By the time you reach the part you need, the status line and actions are gone, and the reply to the review looks exactly like another top-level comment.

The redesign does not throw away XTStack's identity. It keeps the dark navy canvas, Host Grotesk + Martian Mono, the icon rail and the keyboard-first habits. It changes the information architecture:

- **A compact header** with one status cluster, three quiet tabs, and an overflow menu for rare admin actions.
- **A readable Overview** with a ~864 px main column and a sticky 324 px rail for Checks, Reviewers and Details.
- **Progressive disclosure for machine output**: description summary + evidence strip, a structured review-summary card with score/severity and a nested reply, folded evidence thumbnails, and a readable Conversation section.
- **One review bar** at the bottom for vote + drafts + Submit review, instead of a Vote button in the header and another vote state in the footer.
- **A compact Files workbench**: one compare toolbar, a grouped/searchable file list with read progress, a clear per-file header, readable add/remove colors and working Unified/Split views.
- **An Activity timeline** that groups commits under their pushes and anchors them to the moment you last reviewed, with checks alongside.

![Redesigned Overview](shots/overview-dark.png)

---

## 1. What I actually inspected

| Item | Live value on PR 8803 |
|---|---|
| PR | `feat(graph-v2): serve core platform reads from Graph v2 (47103)` |
| Author / reviewer | Veronica Thomas · required reviewer, **No vote** |
| Branches | `feature/47103-graph-v2-core-reads` → `develop` |
| Files / line changes | **22 files**, **+847 / −72** |
| History | **3 pushes**, **6 commits**; main contributor Thinh Pham (6 commits) |
| Checks | **3 required queued** (Build #22823, Minimum reviewers, Required reviewers) + codecoverage (optional, N/A) |
| Description | **3,942 chars**, 4 embedded screenshots, rendered **3,471 px tall** |
| Review summary comment | **8,022 chars**, 4 Major + 5 Minor findings, verdict Request Changes, score 24/100 |
| Reply to the review | **749 chars** (`Fixed in 4fc61428b...`) |
| Other thread | Evidence (overflow) — **2,400 chars**, 8 images, Closed |
| Overview document | **10,424 px tall** at the collected 1702×1070 window |
| Main column / reviewer rail | **1,382 px** main; **252 px** fixed rail (from the current layout code) |

Evidence captured from the live app:

- [Live Overview — mid-scroll, dark, PR 8803](before-live-overview.webp) (the “Copied URL” toast was from inspecting the share action; it is kept because it shows another transient overlay covering content)
- [Live Files — dark, PR 8803](before-live-files.webp)
- [Demo Overview from the earlier audit](before-demo-overview.png) — same layout at 1440×900, shows the top of the screen and the reviewer sidebar

---

## 2. What is wrong, ranked by impact

### 2.1 “Overview” has no overview

The screen that should answer *what is this, is it safe to merge, what needs my attention?* instead opens on raw prose and never surfaces the answer. The first screen of the live PR is the middle of a wall of bullets; the tab has no summary, no status, no findings count, no review score, no thread state, no next action.

The 24/100 score, Request Changes verdict, 9 findings and resolution are buried in an 8k-character comment that has no visual hierarchy of its own: headings are tiny, list bullets are nested with large indents, and bold labels run into sentences. The actual state of the PR (“3 required checks have not passed”) lives at the very top of a 10,424 px scroll and is gone by the time you read anything.

Machine-generated and human content are rendered identically. Raw HTML comments from the description (`<!-- verify-screenshots:start -->`) are visible in the a11y tree and the rendered text. Evidence screenshots are placed inline at full width: the four images in the live description are each ~570 px tall, with labels like “After:” and “More evidence: see PR comment” repeated per criterion.

### 2.2 The reading measure is too wide and the rail disappears

The main column stretches to ~1,382 px while the rail is fixed at 252 px. At the captured 1702×1070 window, that is roughly 150–170 characters per line of review prose. The rail is not sticky: it sits at the top of a 10k-pixel column and scrolls out of view. So when you are deep in the content you get neither a readable measure nor the contextual sidebar that was supposed to help. The space on the right of the text is simply empty.

### 2.3 Every control is competing with every other control

On Files, before any code appears there are:

1. Global top bar.
2. PR title + meta + **Overview/Files/Activity** segmented control + **Unified/Split** segmented control + **Vote: No vote**.
3. Compare bar: **CHANGES** + **All changes ▾** + **to** + **Push 3 of 3 ▾** + **CHANGES SINCE MY LAST COMMENT**.
4. Files header: **FILES**, **0 of 22 read**, **Unread**, hide-pane icon; then the diff header with file path, Added, +65, **MARK READ**.
5. Code finally starts.

The same facts appear in multiple places: vote in the header *and* in the bottom bar; comment counts in the header and in the thread copy; changes in the compare bar and in the push list. All controls use a small set of similar pill/outline treatments, so nothing reads as primary. The PR-level admin actions (Mark as draft, Abandon, Auto-complete, Complete) sit inline next to content in the Overview, competing with the review workflow.

### 2.4 Comments do not show who wrote them or what is a reply

This was the most direct complaint, and it was true. The root review summary and the follow-up “Fixed in 4fc61428b…” were rendered as two identical blocks: avatar + timestamp + body, no author name in text, no nesting, no reply label. The only way to tell they were related was to infer it from the content. A thread with multiple authors looked like several unrelated comments stacked vertically.

**This is fixed in the app now.** See section 3.

### 2.5 Files feels like a terminal dump, not a review surface

- The tree expands every folder and subfolder of all 22 files. On the live PR that produces five levels of indentation before the first file, and the view cannot answer “what have I not read yet?” without scanning tiny mono counters.
- File names, directory names and line stats all use the same tiny, wide monospaced voice. Long paths truncate in the middle of the tree; the file header truncates the path while showing a separate “Added” label and separate total.
- Additions and deletions do not read as green/red at a glance. The live diff renders almost everything in one pale ink and blue selection strips, with minimal syntax separation. On a 65-line added file this turns the pane into a uniform blue slab.
- Three stacked headers plus two compare dropdowns bury the actual code. The selected file is distinguished only by a blue-tinted row, and the “0 of 22 read” progress is rendered at 10–11 px in a corner.

### 2.6 Activity is three disconnected tables

The Activity tab still shares the old table model: Checks/Builds, Pushes and Commits are three separate lists with the same row shape and no relationship between them. A push is just a label; the commits under it are not grouped; “Push 2” does not say it is the revision you reviewed; the new commit after your review is not called out. There is no direct “show me what changed since I last reviewed” action in the timeline. On PR 8803 this matters: you reviewed push 2 at 08:43 and push 3 landed at 09:21 with one new commit.

The template-level screenshot from the earlier audit ([fixed-pr-activity.png](../ux-audit-2026-12-28/fixed-pr-activity.png)) shows the same structure; the Activity screen itself was not re-captured live for PR 8803 because I left the live window alone while the Mac was in use.

### 2.7 Visual noise and weak hierarchy

- Tiny 9–11 px all-caps monospaced labels are used for both section titles and metadata, while important state (queued checks, verdicts, unresolved count) is often the same weight and size as secondary text.
- Rounded pills and rectangular 2 px chips are mixed freely. Some labels are sentence case, some uppercase, some monospaced, with no consistent rule.
- Line height in dense prose is tight (18–20 px at 13–14 px type) and paragraphs are separated only by tiny gaps.
- The right rail only contains reviewers; it leaves a large empty area below while the main column gets all the content.

### 2.8 The focus border on first open

Opening a screen painted a 2 px focus ring 3 px outside the whole table/list/row, because `focus_screen` and `focus_home` focused their content with the ring forced on. The ring looked like a mysterious active border around the list. **This is fixed in the app now.** See section 3.

---

## 3. Fixed in the app in this pass

### 3.1 Reply vs. comment hierarchy

The PR Overview now renders each thread as a bordered card with a root comment and a separately grouped reply area:

- **Root:** avatar + author name + `opened this thread` + time, then the body.
- **Replies:** an indented, tinted block with a left thread rule, a `1 reply` / `N replies` header, and per-reply headers reading `Name` + `replied` + time.
- A same-author reply (as on PR 8803, where Veronica replies to her own automated review) still reads as a reply because the verb and the nesting are different.
- One-comment threads get no reply group or reply header. Reply drafts and the reply composer stay inside the reply group, and the `Reply`, `Resolve`, `Status`, draft Edit/Remove and `reply-{id}` keys are preserved.

Changed: [review.rs](../../crates/xtstack-ui/src/review.rs) (thread cards, `comment_head`, `root_comment`, `reply_comment`, `replies`). Tests: [feedback_021.rs](../../crates/xtstack-ui/tests/feedback_021.rs) — 7 tests covering nesting geometry, visible author names, same-author replies, draft/composer keys, single-comment threads and desktop/large-text fitting.

![Real app: replies are now nested and labelled](shots/app-reply-thread-dark.png)

This is the same thread structure the prototype then restyles (tinted/card-like in the app today; lighter and more spacious in the prototype). The fix is already live in `target/debug/xtstack-gui`.

### 3.2 No more stray focus ring on first open

`focus_screen` now computes `let ring = tx.by_keys()` and passes it to every focus target it sets: the project chooser, taskboard cards, tables for Work/Sprint/Query/Inbox, and query/sprint fallback buttons. `focus_home` and the Home row/group navigation do the same. The Review scroll documents continue to focus without a ring.

Result: keyboard focus still lands on the right target so arrows/Enter/Tab work immediately, but pointer-opened screens and the initial Home screen no longer draw a ring around the whole list. Keyboard opens (`Cmd+1..6`, Tab, arrows) still draw the ring, as keyboard users need.

Changed: [app.rs](../../crates/xtstack-ui/src/app.rs) (`focus_screen`) and [app/dash.rs](../../crates/xtstack-ui/src/app/dash.rs) (Home focus/navigation helpers). Tests: [feedback_022.rs](../../crates/xtstack-ui/tests/feedback_022.rs) — 4 tests covering startup, pointer rail clicks, pointer-opened Review, keyboard shortcuts, Space-to-choose-project, Tab after pointer-open, and Down-arrow Home navigation.

Before → after on the PR list, same focused element (`table`), same click script:

| Before | After |
|---|---|
| ![Focus ring around the PR list](before-focus-inbox.png) | ![No focus ring after fix](after-focus-inbox.png) |

Full before/after evidence, trees and replay scripts: [reports/focus-ring/README.md](../focus-ring/README.md).

### 3.3 Verification

- `CARGO_INCREMENTAL=0 cargo test --workspace --no-fail-fast` → **exit 0**, all suites green, including the new `feedback_021` and `feedback_022`.
- Targeted UI runs: `feedback_021` 7/7, `feedback_022` 4/4, `feedback_016` 9/9, `flows` 37/37, `layout_014` 27/27, `layout` 19/19.

---

## 4. The redesign

### 4.1 Principles

1. **One home for each fact and each action.** Status in the header and rail; review in one bottom bar; admin actions in an overflow menu; compare controls only inside Files.
2. **Read first, scan second.** Prose gets a restrained measure (~860 px in a 1600 px window) and 22 px leading. Summary/status sits above it; the rail stays in view.
3. **Human content and machine output are visibly different.** Automation gets a labelled summary card with score and severity, plus an explicit “Read full review” expansion. Evidence was made for scanning, not for a 2,400 px scroll: fold it into a strip, then thumbnails.
4. **A reply is visibly a reply.** Root and reply have different headers, indentation and threading rules; replies sit inside the root’s card.
5. **Calm chrome, not fewer capabilities.** Tabs become underline tabs; primary actions are white (dark) / navy (light); secondary controls are quiet until hovered. The keyboard model, rail, palette, status colors and typography remain.

### 4.2 Before → after moves

| Today | Prototype |
|---|---|
| Overview opens on a 10,424 px document with no summary | Overview opens on a compact description card + review summary card + conversation; the reader can stop at the first screen |
| Description inline evidence: 4 full-width images, raw HTML comments, repeated “After/More evidence” | Folded to an evidence strip (`4 of 4 covered`, `View 4 screenshots`); full description and evidence available on demand |
| 8,022-char automated comment dumped as prose | Labelled `Automated review` card with verdict chip, 24/100 ring, 4 Major / 5 Minor / 0 Critical / 21 of 21 files, 4-blocker summary, `Read full review` expansion; reply shown nested underneath |
| Root and reply look the same; no author names | Root: name + `opened this thread`; reply: indented with thread rule + `Reply` tag + time + `Resolved`; later fixed in the app too |
| Vote in header and footer; admin actions inline; multiple segmented controls | One review bar: vote selector, draft count, contextual helper, `Submit review`. Admin actions in the `⋯` menu. Tabs use a single underline language |
| 1,382 px main column, non-sticky 252 px rail, giant empty right side on scroll | 864 px main column + sticky 324 px rail (Checks, Reviewers, Details) that remains in view |
| Files: 4 chrome bands, fully expanded 22-row tree, monochrome-ish diff | One compare toolbar, grouped tree with search/read-only filter/progress, 46 px file header, green/red gutters and tokens, working Unified/Split |
| Activity: three separate flat tables | One timeline grouped by day and push, commits nested under pushes, review event inline, `New since your review` badge, checks in the rail, one-click “Review changes since 18 Dec, 08:42” |
| Status hidden after 50 px of scroll | `Open` + `3 checks pending` always visible in header; check details in the sticky rail |

### 4.3 Overview

![Overview — top](shots/overview-dark.png)

- **Header:** breadcrumb, title with `Open` and `3 checks pending`, one meta line (author, opened, branch pair, 22 files +847 −72), and three icon actions: copy link, open in Azure DevOps, `⋯` menu. No Vote or review button in the header.
- **Tabs:** `Overview`, `Files 22`, `Activity 3` as underline tabs (amber for the active tab). Right side is quiet context (`Last activity 18 Dec, 09:21 · Synced from Azure DevOps`).
- **Description card:** the two-sentence summary that matters, the work-item reference, an `Acceptance evidence` strip (4 of 4 covered + AC1–AC4 chips + `View 4 screenshots`), an explicit `Show full description` toggle, and the character count. Opening it reveals the flow code block, all four AC descriptions, Merge danger, Blast radius and follow-ups in place. This is what the old 3,471 px block was for; it is now 269 px by default.
- **Review summary card:** the thread is visually one unit. Header says `Veronica Thomas` + `Automated review` + timestamp + `Claude Code` + verdict `Verdict: Request changes`. Score ring 24/100, counts for Major/Minor/Critical, files reviewed; a short four-blocker quote replaces most of the opening of the automated review. The reply is nested below with its own `Reply` tag, timestamp and `Resolved` pill. `Read full review` expands findings as severity-tagged rows inside a bounded scroll region — the card does not push the conversation off the planet.
- **Evidence thread:** a compact card with an explicit `Comment` root label, `Closed` state, title + one-line preview, chips (`4 AC groups`, `8 images`, test PASS) and an expand chevron. Opening it shows four thumbnail tiles rather than 570 px inline screenshots. In the app these would be actual image thumbnails with click-to-zoom.
- **Composer:** a single quiet card at the bottom (`Write a comment…` + `Comment`), instead of a large outline button divorced from the thread list.
- **Right rail:** sticky Checks (queued/required vs optional N/A; `See timeline`), Reviewers (one required reviewer, `No vote`, quiet `+ Add`), and Details (repo, target, source, changes, commits, contributor, linked work items).

![Overview — conversation and nested reply](shots/overview-conversation.png)

![Overview — Read full review expanded in place](shots/overview-review-expanded.png)

![Overview — evidence expanded as thumbnails](shots/overview-evidence-open.png)

![Overview — full description expanded](shots/overview-description-open.png)

### 4.4 Files

![Files](shots/files-dark.png)

- **One toolbar:** `COMPARE` + two compact selects (`All changes → Push 3 of 3`) + `Changes since my last comment` (history icon), then a `Unified | Split` segmented switch on the right. The file tree and diff now share the top edge instead of stacking headers above the code.
- **File tree:** 318 px muted pane with:
  - `Files 22` and `0 of 22 read` + a 2 px progress line.
  - Filter input and an `Unread` toggle (both wired in the prototype; every row is toggleable with the circle, updating the count and progress).
  - Two top-level groups (`src/api/v2/ids` 6, `src/services` 16) collapsed/expanded with chevrons, file basenames as the primary label, full path on hover, and explicit `+green / −red` stats.
  - Selected row: blue-tinted fill, 2 px left accent, brighter name.
- **Diff:** 46 px header with dim directory + bold filename, `Modified` status, `+26 −3`, `9 of 22` position, previous/next buttons, `Mark read`, `⋯`. The code starts immediately below.
  - Code is 9.6 px mono at 19 px leading with real syntax token colors (keywords, strings, numbers, comments) and readable contrast.
  - Additions/removals have tinted rows, colored gutters, a 2 px edge bar, and explicit `+`/`−` line numbers. `+` comment buttons appear on row hover.
  - Unified shows both old and new line-number columns; Split renders aligned old/new panes (click `Split` in the prototype to see it). Both work for all 22 files.
- **File tree scope:** every file row is wired. The prototype embeds the real diffs for all 22 files from PR 8803; the default selection is `src/services/birthday/birthday.v2.ts` (9 of 22) because it demonstrates both additions and deletions.

![Files — Split view](shots/files-split-dark.png)

### 4.5 Activity

![Activity](shots/activity-dark.png)

- **Timeline:** the main column is now chronological, with day dividers (`18 December`, `17 December`).
  - `Push 3 · 09:21` gets a `New since your review` chip and its commit (`27d81621`, style: biome format test files).
  - `You reviewed push 2 · 08:43` is a timeline event with your avatar; link to the review in conversation.
  - `Push 2 · 08:42` with `4fc61428` (the fix).
  - `Push 1 · 14:59 · 4 commits` expands into the four commits in that push with their short SHAs and author.
  - A `Review changes since 18 Dec, 08:42` button at the top right jumps to Files for the delta that matters.
- **Right rail:** full Checks & policies card (Build #22823 queued + required; Minimum number of reviewers; Required reviewers; Code coverage N/A optional), an explanation that policies re-evaluate after each push, and Reviewers.

### 4.6 Review bar

Always visible at the bottom of every tab:

- Your avatar + `Your review` + a vote button (`No vote`) that opens the five Azure DevOps votes (Approve, Approve with suggestions, Waiting, Reject, No vote).
- `0 draft comments` as a quiet affordance.
- A contextual helper (“Add a comment or choose a vote to submit” → “Approving this pull request”, “Requesting changes”, etc.).
- `Submit review ⌘↵`, disabled until there is something to submit, then the only white primary control on the screen.

Choosing a vote in the prototype enables the button, updates the helper, and updates the reviewer vote state in the rail. Submitting shows a confirmation state. Posting a comment from the composer adds a root comment with the explicit `Comment` label.

### 4.7 Light theme and narrow widths

![Overview — light theme](shots/overview-light.png)

The same structure with light tokens (`#F4F6F9` canvas, white cards, navy primary, lighter tints for statuses) — not just an inverted palette. The layout was also checked at 1180, 980 and 760 px with no horizontal overflow. At <=980 px the right rail moves below the main column in a two-column grid; at <=760 px it stacks to one column and the rail collapses. See [overview-narrow.png](shots/overview-narrow.png).

### 4.8 Try the prototype

Open [prototype.html](prototype.html) in a browser. It is a self-contained HTML/CSS/JS prototype with no network requests (fonts are copied locally from the app).

Wired interactions:

- switch Overview / Files / Activity
- expand/collapse full description, full review, and evidence
- select any of the 22 files; search the file list; filter unread; mark read; mark viewed via the circle; previous/next file
- Unified / Split diff modes; hover a line to reveal its comment `+`
- open the Vote menu, choose a vote, watch the bar and rail update; click `Submit review` for the confirmation state
- write and post a root comment in the composer
- `?tab=files`, `?theme=light`, `?review=open`, `?evidence=open` URL parameters are also supported

Not real product behaviour: avatars are initials, evidence thumbnails are placeholder tiles, expanded long-form copy is condensed to keep the prototype self-contained, and the code diffs for special file types are the literal text from the PR (no syntax grammar for JSON/TypeScript edge cases).

---

## 5. How to build it

The prototype deliberately reuses the app's tokens (color names, fonts, icon rail, keyboard map) so this is a layout and component refactor, not a visual-platform rewrite.

| Phase | What | Where | Effort | Risk / tests |
|---|---|---|---|---|
| **0 — landed** | Reply/comment hierarchy; remove stray screen focus ring | `review.rs`; `app.rs`, `app/dash.rs` | done | tests added in `feedback_021`, `feedback_022`; all green |
| **1 — skeleton** | Center/limit the page to ~1280 px; dark/light tokens for cards; restructure `review::view` header into title row + underline tabs + overflow menu; move vote to the bottom review bar; make the Overview rail sticky; move Unified/Split into the Files toolbar | `review.rs`, `pull.rs`, `theme.rs` (card/radius tokens), `icons.rs` (overflow/copy/history icons) | 0.5–1 day | Medium: layout tests reference `review-head`, `page-*`, `pr-main`, `pr-sidebar`, `pr-checks`; keep keys and update assertions in `feedback_016`, `layout_014`, `feedback_015/017`, `pulls.rs` |
| **2 — Overview content** | Markdown post-processing: drop HTML comments, render long descriptions as summary + fold; group evidence images into a strip/thumbnail viewer; collapse long comments / detect automated reviews with structured header (fallback: generic long-comment fold); thread cards (already done) + composer | `text.rs`, `pull.rs`, `review.rs`, maybe new `review/evidence.rs`, core `model.rs` if adding `Comment.kind`/`is_bot` | 1–2 days | Medium. Keep raw markdown available behind `Show full description` / `Read full review`. Add UI tests for collapsed/expanded state and no raw HTML comment leaking. |
| **3 — Files workbench** | Grouped/searchable tree with read progress and unread filter; one compare toolbar; file header; green/red diff look + stronger syntax theme; working Split; restore keyboard shortcuts and read-on-next-unread (`V`, `]`, etc.) | `review.rs`, `panes.rs`, `theme.rs`, possibly `rune-kit` diff look parameters | 1–2 days | Medium. Treat the diff widget as an internal component; tests for tree rows, read state, split/unified at narrow widths (`layout_014`). |
| **4 — Activity timeline** | Merge pushes + commits into day/push groups; review event; mark new-since-review; keep checks in the rail; link to Files with the compare range | `pull.rs::activity` | 0.5–1 day | Low. Existing `pr-checks`, `pr-pushes`, `pr-commits` tests can be preserved as nested keys or updated. |
| **5 — polish** | Light-theme pass, responsive breakpoints, hover/focus states for new controls, keyboard help/`?` overlay entries, visual snapshot suite | `theme.rs`, `review.rs`, `scenes.rs`, `tests/design.rs`, `layout_014` | 0.5 day | Low, but snapshot churn is expected. |

### If you only do three things next

1. **Cap the wording and pin the context**: main column ~860 px + sticky 324 px rail, and make the review summary / long comments collapse by default. This alone turns the 10,424 px wall into a screen you can read in 30 seconds.
2. **Deduplicate the review actions**: remove the Vote control from the header, move admin actions into `⋯`, and make the bottom review bar the only place to vote or submit.
3. **Fix Files chrome and color**: one toolbar, fewer expanded tree rows, and real green/red + syntax contrast. The code is the most important content in the tab; it should not be the fourth thing down.

### Decisions I would like from you before implementing phases 1–4

1. **How should the review summary be modelled?** The prototype shows the ideal structured card (score, severity counts, blockers). For a generic app we can: (a) render every long comment as a collapsible card with author/bot label and preserve its markdown, or (b) add a small structured `PrCommentKind`/metadata path for automated review output and fall back to (a). I would ship (a) first and add (b) only if automation format is stable.
2. **Do we want a summary description, or the full description by default?** The prototype folds long descriptions with a summary + evidence strip. Some teams may want full markdown first; we can make the threshold a setting or simply fold anything over ~1,500 chars.
3. **Should line comments compose inside Files?** Today the diff can open a composer for a line, but the conversation lives in Overview. For a focused review loop I would keep the thread in Overview but also show inline threads at the commented line; that is a bigger change than this pass.
4. **Vote model:** the prototype keeps all five Azure DevOps votes in a dropdown and updates the rail. If you want fewer clicks, we can add quick Approve / Wait / Reject buttons next to the dropdown; I would not remove any of the five values.
5. **Tree default state:** grouped-collapsed vs grouped-expanded. The prototype shows both groups expanded and 6 of 16 rows over the fold; a persisted “remember my tree” preference would solve the 22-file case.
6. **Implementation sequence:** I would do 1 → 2 → 3 → 4, each as a self-contained PR; phases 1 and 2 deliver most of the UX improvement.

---

## 6. Files in this folder

| File | Purpose |
|---|---|
| `README.md` | This report |
| `prototype.html`, `prototype.css`, `prototype.js`, `files-data.js`, `fonts/` | Interactive prototype and its real PR 8803 diff dataset |
| `shots/overview-dark.png` | Main Overview redesign, dark, 1600×1000 @2× |
| `shots/overview-conversation.png` | Conversation and nested reply / evidence / composer detail |
| `shots/overview-review-expanded.png` | Expanded `Read full review` state |
| `shots/overview-evidence-open.png` | Evidence expanded as thumbnail tiles |
| `shots/overview-description-open.png` | Full description state |
| `shots/files-dark.png` | Files redesign, Unified view |
| `shots/files-split-dark.png` | Files redesign, Split view |
| `shots/activity-dark.png` | Activity timeline |
| `shots/overview-light.png` | Light theme |
| `shots/overview-narrow.png` | 1180 px responsive state |
| `shots/app-reply-thread-dark.png` | Real app after the reply-hierarchy fix (demo data) |
| `before-live-overview.webp`, `before-live-files.webp` | Real PR 8803 screen before the redesign |
| `before-demo-overview.png` | Prior demo capture of the Overview top |
| `../focus-ring/` | Before/after evidence and replay scripts for the focus-ring fix |

---

## 7. Verification and limits

- **Full workspace test suite:** `CARGO_INCREMENTAL=0 cargo test --workspace --no-fail-fast` → exit 0 after both fixes.
- **Real app:** rebuilt `target/debug/xtstack-gui`; reply-thread snapshot rendered from the built binary at 1600×1000. The machine was in active use while the live window was open, so the two fixed screens were verified through the real app snapshot pipeline rather than by driving the live window again.
- **Prototype:** Playwright/Chromium 1600×1000 @2× screenshots; no page errors or console errors; no horizontal overflow at 1600, 1180, 980 or 760 px; all 22 file rows and both diff modes render; tab switching, review/evidence/description expansion, file selection, search/unread/read toggles, vote menu, comment posting and submit confirmation were exercised.
- **Data:** PR 8803 was read live through XTStack's CLI (`pr show --json`, `pr diff --json`) on 2026-12-28. Times in the prototype are local (Asia/Saigon) matching the app's display. Diff content in `files-data.js` is the literal old/new text from the PR; the UI around it is the prototype.
- **Not changed:** the live app's larger layout, Files/Activity visuals and core data model are untouched beyond the two fixes described in section 3. All pre-existing uncommitted work on `fix/comment-pictures` is preserved; nothing was committed.
