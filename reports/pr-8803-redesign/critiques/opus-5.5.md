Start with `prototype.css:23–79`: set `--amber` to `#F8C000`, set every `border-radius` to 0, and delete `--shadow`. The current amber (`#f5c451`) is not the brand amber.

## 1. Verdict
This is a well-structured, competent dark SaaS review screen that could ship under any brand. It uses XionTech's fonts and navy but not its grammar. Saira is loaded but never used, amber means "warning", and the screen is built from rounded, shadowed cards with no dots, survey marks or light. The structure is right. The voice is missing.

## 2. Protect
- The 864px column with the sticky rail, the folded machine output, and the "4 blockers" sentence.
- The single review bar at the bottom.
- The file tree grouped by folder, the "Changes since my last comment" control, and the Activity timeline grouped by push.

## 3. Five moves
1. **Give the title the logo's voice, in mixed case.** Split `feat(graph-v2):` into a 2px Martian Mono 10px chip, `FEAT · GRAPH-V2`, in the meta row. Do not put it above the title (that would be an eyebrow). Set "Serve core platform reads from Graph v2" in Saira 700 at `font-stretch:125%`, 28px, line-height 1.06, max 2 lines. The footer headword "Xi·on·tech" is the precedent for Saira in mixed case. Set section heads (DESCRIPTION, CONVERSATION, CHECKS) in Saira 700 at 13px uppercase. Set every figure (24, 4, 5, 21/21, +847) in Saira 760 with tabular numbers.
2. **Remove the cards.** Use radius 0, no `box-shadow`, and 1px hairlines at `rgba(255,255,255,.12)`. The main column sits on Night (`#030813`). The rail is a Night Band (`#07101F`) column with a 1px left hairline, as in the value-column precedent, not three floating boxes. Chips use 2px radius. Buttons are pills only: 32px tall, Martian Mono 500 11px uppercase. Submit is a Snow fill with Navy Ink text that turns amber on hover.
3. **Mono means machine, at 10px or more.** Mono now runs at 7.8–9.6px, below the system's 10px floor. Tabs become `OVERVIEW · FILES 22 · ACTIVITY 03` in mono 11px, with a 2px amber rule that grows from the start (0.5s expo), like the header's active marker. Rail labels are mono 10px uppercase in Dim Night. Values are Host Grotesk 13px.
4. **Take status away from amber.** Amber now marks pending checks, the Minor count, the Automated badge, the tab rule, the rail marker and "New since your review". Change it as follows:
   - **Pending:** Mist text plus the preloader's 8-dot `steps(8)` spinner.
   - **Minor:** Mist.
   - **Request changes:** Error `#FF9A7A`.
   - **Automated review:** remove the ✦ sparkle (DESIGN.md bans sparkle icons for AI) and use a mono `AUTOMATED` tag.
   - **Amber stays only for:** the active tab rule, focus rings, the readiness diamond (see section 4), and "new since your review".
5. **Use the mark, dots and flat avatars.** Replace the gradient "X" tile with the traced XT mark (navy `currentColor` plus the amber swoosh). Draw the icon-rail glyphs on the 13×13 dot grid at 24px. Make avatars squares in Brand Navy with Saira initials (the Leadership precedent), with no gradients.

## 4. Signature moment: the readiness ridge
Replace the red conic score ring with a 40px strip under the title. It is a dot-matrix ridge silhouette, 6px pitch, body in navy at 16%, ridge line at 62%.
- **Ticks:** survey ticks run along the base in mono 10px: `0 · 50 · 80 MERGE · 100`.
- **Diamond:** one amber diamond, 10px and rotated 45°, sits at the score (24). This is the ridge rider from the landing page.
- **Gates:** each one (checks, reviewers, open threads, score) is a 10px square marker on the ridge with a 1px leader to a mono label, as in the hero callouts. Open markers are hollow; passed markers fill with Snow.
- **Merge ready:** only when every gate passes does a dawn limb rise behind the header, once, at full opacity (Night → Limb Deep → Glacier, with a 42% amber ellipse). It stays as the "ready" state, 48px tall, and never under text.

This uses less than 1% of the viewport in amber. It reads as data first and as the brand second.

## 5. Tensions and how to adapt them
- **Uppercase Saira vs long titles:** uppercase only for headings of 3 words or fewer. User text is never uppercased.
- **Dot icons vs legibility:** at 16px, 13×13 dots turn to mush. Use dot glyphs at 20px or more only (rail, empty states). Inline 14px icons stay as 1.5px strokes.
- **The 5% amber limit:** in an app, amber means "you, now": your turn, your focus, what is new since you last looked. Status is never amber.
- **No shadows:** menus and popovers use a Night Band field with a 1px hairline at 27%. That is enough.
- **Density:** take the voice, not the spacing. Use a 4px grid, Host Grotesk 14/1.55 prose at max 72ch, and no 120px sections.
- **Diff colours:** green is not in the palette. Keep green and red for diffs only, but lower the saturation. Changing diff colours would break reviewers' muscle memory.

## 6. Details that make people look twice
- **Clocks:** timestamps like the landing-page ticker, e.g. `17 DEC 15:24 ICT`, tabular, with the time zone shown. "Synced just now" becomes `SYNCED 09:21 ICT · ADO` in mono 10px.
- **Read progress:** "0 of 22 read" becomes a row of 22 dots that fill to Snow as you press "Mark read".
- **Hunk headers:** `@@ -1,9 +1,32 @@` becomes a 2px survey chip with a 1px leader into the gutter. Line numbers use Dim Night mono 10px.

## 7. Avoid
- 3D particles, contour wallpaper behind text, giant background type, scrubbed two-tone headlines.
- Glow around any UI element: glow belongs only to light sources.
- Climbing words in labels ("Summit", "Base camp"). The Plain-Words Rule says labels use business words.
- Saira on body text or comments, or uppercase prose.
- Amber in more than one place per region.

Next action (about 15 minutes): make move 2 (radius 0, delete `--shadow`, rail on Night Band), then re-shoot `overview-dark.png` and compare it to the landing hero.
