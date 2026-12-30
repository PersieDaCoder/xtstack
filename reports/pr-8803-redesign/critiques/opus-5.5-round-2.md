Change the `#8803` route tag in `prototype.css` from amber to Mist. Right now the loudest amber on the screen is an ID, not something the reviewer has to do.

## 1. Verdict
The header now looks clearly XionTech: the Saira title, the XT mark, the mono chips and the dot spinners. A designer would stop at the header, then scroll past, because below the tabs the screen is still bordered boxes on Night Band.

## 2. What now works
- **Score ruler:** the Saira `24` on 25 ticks with one diamond is the first element only XionTech could make. It shows data first and brand second.
- **Activity diamond:** the diamond on "You reviewed push 2" on a hairline timeline makes amber mean "you", as intended.
- **Dot spinners and 22 read ticks:** they bring in the preloader's look at no cost.
- **2px chips vs pills:** you can now tell a status from a control by its shape alone.

## 3. Three highest-impact changes
1. **Fix the amber order.**
   - `#8803` at 34px is the biggest amber area in every shot. That breaks the Amber Ration Rule. Set it in Mist.
   - Drop "(47103)" from the title. The AB#47103 chip and the branch name already show it.
   - Activity has 4 amber marks in one view: the push 3 square, the "new since your review" chip, the diamond and the tab rule. Keep the diamond. Make the push 3 square Snow and the chip an amber dot with Mist text.
   - On the ruler, make the filled ticks Snow. Only the diamond stays amber.
2. **Remove the last boxes.** Threads, the timeline, the rail and the expanded findings all still have a 1px border on 4 sides. The findings are a box inside a box, and the rail floats with gaps above and below.
   - Make the rail a full-height Night Band column with only a left hairline.
   - Split threads with a top hairline and an avatar gutter.
   - Show findings as a flat list with a 2px severity rule on the left.

   This change does the most to move the screen from "dark SaaS in Saira" to Night Ascent.
3. **Put the merge threshold on the ruler.** The ruler shows 24 but not 80, so "BELOW MERGE THRESHOLD" has to be said in text. Add a Snow tick at 80 labelled `MERGE`. The gap between the diamond and that tick is the story of this PR.

**Over-applied: green.** OPEN, 4 OF 4 COVERED, 0 CRITICAL and RESOLVED are all green, and green is not in the palette. Keep green for diffs only. Make OPEN a Snow outline chip and COVERED Mist.

## 4. One idea I would still fight for: merge gates and the dawn state
Put the 4 gates (checks, reviewers, open threads, score) on the ruler as hollow squares that fill with Snow when they pass. When all 4 pass, a 48px dawn limb rises once behind the header and stays: Night → Limb Deep → Glacier, with a 42% amber ellipse.

It matters because the screen now looks the same at 24 as at 100. Dawn is the brand's core story, and "ready to merge" is the one moment a reviewer waits for. A glow is allowed there because the dawn is a light source.

## 5. Regressions and tensions
- **Daylight:** in `overview-light.png`, the active OVERVIEW tab, + COMMENT, Read full review, Show full description and the NO VOTE border are almost invisible. `activity-light.png` looks correct, so either the shot was taken mid-transition or a token is wrong. Re-shoot after transitions end. The disabled SUBMIT REVIEW is pale blue on white in both light shots, and that fails contrast.
- **Title:** it fits on one line only because this title is short. A 90-character title would wrap to 3 lines. Cap it at 2 lines and shrink the header to one 15px line on scroll. The header already takes about 22% of the viewport, and more on a laptop.
- **Mono case:** "Required", "Repository", "0 draft comments" and the timestamps are mono in sentence case. In DESIGN.md, mono labels are uppercase. Make them uppercase Micro, or move the values to Host Grotesk.
- **Evidence placeholders:** they look like loading skeletons and need a disclaimer. Show a file list (name, size, AC) until real thumbnails exist.
- **Narrow and split views:** in the narrow view the branch chip cuts off at "core-rea" with no ellipsis. In split view, wrapped lines lose the green gutter bar.
- **Duplicate sync labels:** the top bar and the tab row both show sync status. Keep one: `SYNCED 09:21 ICT · ADO`.

**Bar:** at 24 the screen should read as night with one amber diamond far below a Snow merge tick, and at 100 the dawn should rise, so the PR's state becomes the brand moment.
