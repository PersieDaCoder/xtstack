# PR 8803 review screen: critique for the design lead

## 1. Verdict

The prototype is a very good Linear-class dark review tool: correct hierarchy, honest density, nothing wrong. It is also anonymous. Swap the amber for violet and it is any 2025 dev tool. XionTech's identity lives in four things the prototype has none of: Saira 125% display, the survey language (hairlines, 2px chips, dot-matrix glyphs), flat night fields instead of shadowed cards, and amber rationed to one live reading. Every control is a 5 to 12px rounded box, which is the one shape DESIGN.md never uses.

## 2. Protect these

- The 864px column, sticky rail, and folded machine output. Do not touch the information architecture.
- The score ring and the 4 / 5 / 0 / 21 figure row. This is the seed of the dial.
- The "New since your review" marker on the Activity timeline and the "Changes since my last comment" button. These are the product's real differentiator.
- The light theme already obeys the No-Amber-On-Snow Rule with `--amber: #8a6300`. Keep that.

## 3. Five moves

**Move 1. Kill the card, keep the field.** Delete `border-radius: 12px` and `box-shadow: var(--shadow)` on `.card` and the rail panels. Sections become `night-band` fields with square corners and a 1px `line-dark` hairline. Separate rail panels with a hairline, not gaps. The only radii left: `999px` on buttons, `2px` on chips, `0` on everything else. Replace `--glow` (a UI halo) with a dawn: a fixed 1px glacier hairline under the header and a `night → night-band` field change. Light is depth, not blur.

**Move 2. Saira for the header, not the title.** The PR title stays Host Grotesk, sentence case, 22px, because a 60-char conventional-commit title in Saira uppercase is unreadable and breaks the Plain-Words Rule. Saira goes on the number: `#8803` set in Saira 760, `'wdth' 125`, 28px, uppercase, left of the title like a route tag. Section headings (Description, Conversation, Checks, Reviewers, Details, Timeline) become Saira 700 14px uppercase, 0.02em, `wdth 125`. That is where the voice lives: small, repeated, everywhere.

**Move 3. Mono-Means-Machine, applied strictly.** Every pill badge (Open, 3 checks pending, Verdict, Resolved, Closed, Automated review) becomes a 2px chip: Martian Mono 10px uppercase, `0.05em`, no fill, 32% border in its status colour, colour on the text only. Tabs become mono 12px uppercase buttons with the amber 2px underline. The branch pills and `+847 −72` already are mono; now they match their neighbours instead of looking like the odd ones out. `Submit review` becomes the one pill: snow fill, navy ink, amber on hover.

**Move 4. Survey ticks in the rail and diff.** The file tree's round "read" circles become 10px square markers with a hairline leader, the hero-callout device. Read files get an amber-filled square; unread get a 32% outline. The diff gutter gets index ticks every 10 lines in `line-dark`. Tab counts drop the pill and sit as mono `22` after the label with a 3px dot.

**Move 5. Dot-matrix glyphs for status only.** Do not re-render the 18px icon set as dots at 13×13, it will blur. Instead use the dot grid for the five status glyphs: queued, passed, failed, resolved, new-since. These are 13×13, drawn with `radial-gradient` dots, and are large enough to read. Everything else keeps the stroke icons.

## 4. The Night Ascent moment

The automated review's score ring becomes **the altitude dial**. The 62px conic ring becomes a 72px hairline ring with one amber arc (3px stroke, round cap) at 24%, ending in a chevron in `rgba(111,154,245,.4)`. Inside: `24` in Saira 800 24px, `/100` in mono micro below. The verdict row becomes a reading: `ALT 24 M · THRESHOLD 70 M · 4 BLOCKERS` in mono micro. On merge readiness the arc completes and the chevron turns amber, the only "summit" signal on the screen.

That arc plus the active tab underline plus the `X` mark is the whole amber budget. Count it: under 2% of the viewport. The 3 checks pending badge, the Automated review badge, the Push 3 badge and the rail indicator all currently spend amber on things that are not live readings. Move them to mist or glacier.

## 5. Tensions, resolved honestly

- **Saira uppercase vs long titles.** Saira carries labels and numbers under 20 characters. Prose titles stay Host Grotesk. The landing page never had a 60-char heading; the app does.
- **Dot icons vs legibility.** Dots for status glyphs at 13×13 only. Navigation and action icons keep strokes. Document this as an app-only rule.
- **5% amber.** Easier in an app, not harder, because a review screen already needs red and green for the diff. Amber is the reading. Red and green are facts.
- **No shadows vs floating menus.** Popovers and the review bar get a `night` field on `night-band` with a hairline. The bar is already a hard edge at the bottom. Fine.
- **Sparse vs dense.** Density is the app's truth. Keep 14px body and 11px labels. Spend the restraint on radii and fills, not on whitespace.

## 6. Look-twice details

- **The review bar as a reading strip.** Left: `YOUR REVIEW · NO VOTE · 0 DRAFTS` in mono micro with 3px dots. It reads like the landing page's clock bar, and it is the same component.
- **Timeline as a contour.** Date groups in Activity become index contours: a full-width hairline at 15% with the date in mono micro sitting on it, pushes as minor 7% rules. The ridge rider diamond, 14px amber rotated 45°, marks "your last review" on the timeline. The only rotated shape, used once, where it means something.
- **Button labels that shuffle on hover.** Submit review only. The one landing-page gesture that survives into a tool because it answers the pointer.

## 7. Avoid

- No particle mountain, no contour backdrop behind the diff, no giant type band. A review screen is not a scroll story.
- No eyebrow above the PR title. The breadcrumb already does that job.
- No amber text on the light theme. The current `#8a6300` is correct.
- No blur, glass, or gradient text on the score. The dial is hairline and one arc.
- No climbing vocabulary in labels. Altitude lives in the dial reading only.

Next action, under two minutes: in `prototype.css`, delete `border-radius` and `box-shadow` from `.card` and screenshot. That single change shows whether the rest of the direction holds.
