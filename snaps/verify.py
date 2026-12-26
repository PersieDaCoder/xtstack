#!/usr/bin/env python3
import json
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "target/debug/xtstack"
SNAPS = ROOT / "snaps"
TMP = Path(tempfile.mkdtemp())
FAILED = []


MIN_SCENES = ("home", "home-error", "palette-words", "settings", "work-filter-two", "work-missing", "work-saved-list", "bulk", "bulk-review", "breakdown", "breakdown-review", "item-picker", "item-comment", "item-attach", "live-review", "live-unconfirmed", "live-unsure", "create-required", "inbox-follow-up", "pr-overview", "pr-merge", "pr-merge-review", "pull-new", "pull-review", "review-new-push-file", "review-panes-hidden", "review-changes", "review-conflict", "review-long-text", "review-long-conflict", "delete", "work-errors-list", "submit", "submit-new-push", "item", "item-edited", "project-menu", "work-selected", "review", "sprint", "sprint-selected", "sprint-taskboard", "sprint-moved", "query", "query-results", "query-group", "query-text", "create", "create-story", "create-task", "create-review", "inbox", "keys", "accounts", "accounts-expiring", "accounts-trouble", "accounts-remove", "accounts-imported", "add-first", "add-address", "add-scopes", "add-pat", "add-pat-refused", "add-access", "add-projects", "add-projects-unlisted", "add-summary", "replace-pat")


def run(*args, size="1440x900"):
    done = subprocess.run([BIN, "--size", size, *map(str, args)], capture_output=True, text=True, cwd=ROOT, timeout=120)
    if done.returncode:
        raise SystemExit(f"{args}: exit {done.returncode}\n{done.stderr[-2000:]}")
    return done.stdout + done.stderr


class Page:
    def __init__(self, name, *args):
        path = TMP / f"{name}.json"
        run(*args, "--tree", path)
        self.all = json.loads(path.read_text())["elements"]

    def get(self, key):
        return next((e for e in self.all if e.get("key") == key), None)

    def under(self, key):
        root = self.get(key)
        return "" if root is None else "\n".join(e["text"] for e in self.all if e.get("text") and e.get("role") != "mark" and e["path"].startswith(root["path"]))

    def lines(self, key):
        return self.under(key).split("\n")

    def width(self, key):
        return self.get(key)["rect"][2]

    def off(self, key):
        found = self.get(key)
        return found is not None and bool(found.get("disabled"))


def check(name, ok):
    print(("pass  " if ok else "FAIL  ") + name)
    if not ok:
        FAILED.append(name)


def scenes():
    source = (ROOT / "crates/xtstack-ui/src/scenes.rs").read_text()
    return re.findall(r'^    \("([a-z-]+)",', source, re.M)


def snap(job):
    scene, theme, folder, size = job
    out = SNAPS / folder / f"{scene}.png"
    out.parent.mkdir(exist_ok=True)
    run("--scene", scene, "--theme", theme, "--settle", "--snap", out, size=size)
    return out.exists()


def tree(scene):
    return Page(scene, "--scene", scene, "--theme", "dark", "--settle")


def replay(script, scene, mark):
    return Page(f"{script}-{mark}", "--scene", scene, "--theme", "dark", "--script", SNAPS / "scripts" / f"{script}.json", "--at", f"mark:{mark}")


def frames(script, scene):
    text = run("--scene", scene, "--theme", "dark", "--script", SNAPS / "scripts" / f"{script}.json", "--snap", TMP / "f.png", "--at", "mark:end")
    mean = re.search(r"frame cpu mean ([\d.]+) ms p50 ([\d.]+) p95 ([\d.]+) max ([\d.]+)", text)
    over = re.search(r"p99 ([\d.]+) ms, over budget (\d+) of (\d+)", text)
    moving = re.search(r"animating frames (\d+) \(cpu p50 ([\d.]+) p95 ([\d.]+) ms", text)
    print(f"frames {script} {scene}: {moving[1]} moving frames p50 {moving[2]} p95 {moving[3]} ms; all frames mean {mean[1]} p50 {mean[2]} p95 {mean[3]} p99 {over[1]} max {mean[4]} ms, over budget {over[2]} of {over[3]}")


names = scenes()
jobs = [(s, t, t, "1440x900") for t in ("dark", "light") for s in names] + [(s, "light", "min", "1100x640") for s in MIN_SCENES]
with ThreadPoolExecutor(4) as pool:
    check(f"{len(jobs)} snapshots", all(pool.map(snap, jobs)))

page = tree("work")
check("rail, chips, table and account are shown", all(page.get(k) for k in ("rail", "filters", "work-list", "sync", "detail")) and "2 accounts" in page.under("top"))
check("10,000 rows, only the visible ones built", "10000 of 10000" in page.under("sync") and len(page.all) < 1500)
page = tree("work-table-text")
check("a table in a description is locked, and the text around it can change", all(page.get(k) for k in ("ado-description", "description-locked-1", "description-edit")))
page = tree("work-same-id")
check("one ID in three orgs shows three rows", "3 of 10000" in page.under("sync"))
page = tree("review-changes")
check("the review names the account and org", "Writing as alex.demo@example.com to summit-demo" in page.under("review-dialog"))
check("the review shows old and new", page.lines("change-state")[:3] == ["State", "Active", "New"])
page = tree("review-expired")
check("an old review has no confirm", bool(page.get("review-rebuild")) and not page.get("review-confirm"))
page = tree("review-conflict")
check("a conflict has no confirm", bool(page.get("conflict")) and not page.get("review-confirm"))
page = tree("submit-new-push")
check("a new push has no confirm", bool(page.get("new-push")) and not page.get("submit-confirm"))
page = tree("review")
check("300 files", "0 of 300 read" in page.under("read-count"))

check("delete starts disabled", replay("delete", "work-selected", "open").off("delete-confirm"))
page = replay("delete", "work-selected", "wrong")
check("a wrong ID keeps delete disabled, also after Enter and a click", page.off("delete-confirm") and bool(page.get("delete-dialog")))
page = replay("delete", "work-selected", "ready")
check("the right ID enables delete", bool(page.get("delete-confirm")) and not page.off("delete-confirm"))
page = replay("delete", "work-selected", "done")
check("delete hides the row and says nothing was sent", "9999 of 9999" in page.under("sync") and "nothing was sent" in page.under("notice"))

page = replay("update", "work-selected", "edited")
check("an edit opens no dialog and is not sent", not page.get("review-dialog") and not page.off("review-changes"))
page = replay("update", "work-selected", "review")
check("the review step shows both changes", bool(page.get("change-state")) and "6" in page.lines("change-remaining"))
page = replay("update", "work-selected", "done")
check("Cmd+Enter confirms", not page.get("review-dialog") and "nothing was sent" in page.under("notice"))

page = replay("comment", "review", "drafted")
check("a reply goes into the local draft", page.under("draft-summary").startswith("1 draft comment") and "Thanks" in page.under("inline-t1"))
page = replay("comment", "review", "confirm")
check("submit names the account and lists the vote", "Writing as robin.demo@example.com to north-demo" in page.under("submit-dialog") and "Waiting for author" in page.under("submit-dialog"))
page = replay("comment", "review", "done")
check("submit clears the draft and says nothing was sent", page.under("draft-summary").startswith("0 draft comments") and "nothing was sent" in page.under("notice"))

split, unified = replay("split", "review", "split"), replay("split", "review", "unified")
check("split and unified draw differently", {e["path"] for e in split.all} != {e["path"] for e in unified.all})

page = tree("review-long-text")
check("a long text shows changed lines and folds the rest", "lines without a change" in page.under("change-description") and "DEMO line 20." not in page.under("change-description"))
page = tree("review-conflict")
check("the conflict view has no 'No change' text and names the double change", "No change" not in page.under("review-body") and "Both changed" in page.under("change-remaining"))

page = replay("project", "work", "open")
check("Cmd+P lists every project with its accounts", all(t in page.under("project-content") for t in ("All projects", "north-demo / Orchard", "river-demo / Lantern", "summit-demo / Compass", "alex.demo@example.com")))
page = replay("project", "work", "typed")
check("typing filters the projects", "Lantern" in page.under("project-content") and "Orchard" not in page.under("project-content"))
page = replay("project", "work", "chosen")
check("a project filters the work items", "3333 of 3333" in page.under("sync") and "river-demo / Lantern" in page.under("top"))
page = replay("project", "work", "inbox")
check("the project also filters pull requests", "river-demo / Lantern" in page.under("top") and "north-demo" not in page.under("inbox") and "river-demo" in page.under("inbox"))

page = replay("item", "work-selected", "open")
check("Enter opens the item screen", bool(page.get("item-heading")) and "6 of 10000" in page.under("item-place"))
check("the item screen has fields, family, links, comments and history", all(page.get(k) for k in ("item-parent", "item-children", "item-links", "item-comments", "item-history", "description", "criteria", "edit-remaining")))
page = replay("item", "work-selected", "next")
check("J goes to the next item", "7 of 10000" in page.under("item-place"))
page = replay("item", "work-selected", "back")
check("Esc returns to the list", bool(page.get("work-list")) and not page.get("item"))
page = replay("item", "work-selected", "child")
check("a child opens on the same screen with a way back", bool(page.get("item-trail")) and page.under("item-parent").count("1001") == 1)
page = replay("item", "work-selected", "review")
check("the review step works on the item screen", "Writing as alex.demo@example.com to summit-demo" in page.under("review-dialog"))

check("Cmd+3 opens the inbox", bool(replay("keyboard", "work", "inbox").get("tab-mine")))
check("/ finds an ID in every org", "3 of 10000" in replay("keyboard", "work", "found").under("sync"))

page = tree("work")
check("the rail has only screens that work", [e["key"] for e in page.all if str(e.get("key")).startswith("rail-")] == ["rail-home", "rail-work", "rail-prs", "rail-sprint", "rail-query"])
wide, reset, start = replay("panes", "work-selected", "wide"), replay("panes", "work-selected", "reset"), tree("work-selected")
check("the divider drags and a double-click resets it", abs(wide.width("detail") - start.width("detail") - 120) < 3 and abs(reset.width("detail") - start.width("detail")) < 2)

page = tree("sprint")
check("the sprint shows dates, days left, hours and missing plans", all(page.under(k) for k in ("sprint-dates", "sprint-left", "sprint-hours", "sprint-missing")) and "Sprint 42" in page.under("sprint-picker"))
page = replay("sprint", "sprint", "board")
check("the taskboard has a column for each state", all(page.get(f"lane-{s}") for s in ("New", "Active", "Resolved", "Closed")))
page = replay("sprint", "sprint", "moved")
check("a dragged card is an unsent change", "1064" in page.under("lane-Active") and "1064" not in page.under("lane-New") and "nothing was sent" not in page.under("notice"))
page = replay("sprint", "sprint", "review")
check("a dragged card goes through Review changes", page.lines("change-state")[:3] == ["State", "New", "Active"] and "Writing as alex.demo@example.com to north-demo" in page.under("review-dialog"))
check("the confirm says that nothing was sent", "nothing was sent" in replay("sprint", "sprint", "done").under("notice"))

page = replay("query", "query", "ran")
check("a saved query runs", "Task" in page.under("query-results") and bool(page.get("clause-0")))
page = replay("query", "query", "text")
check("the WIQL text replaces the rows", bool(page.get("query-text")) and not page.get("clause-0"))
check("the rows come back and run", "Task" in replay("query", "query", "again").under("query-results"))

page = replay("create", "project-work", "open")
check("New item names the account and the project", "@example.com" in page.under("creating-as") and "river-demo" in page.under("creating-as"))
page = replay("create", "project-work", "blocked")
check("no description, no review", bool(page.get("create-dialog")) and not page.get("create-review-dialog"))
for mark in ("review", "still"):
    page = replay("create", "project-work", mark)
    check(f"a new item is reviewed first and plain Enter does not create it ({mark})", "Writing as" in page.under("create-review-dialog") and "sends nothing" in page.under("create-review-dialog"))
check("creating says that nothing was sent", "nothing was sent" in replay("create", "project-work", "done").under("notice"))

page = replay("accounts", "work", "list")
check("the account label opens Accounts", "Reads" in page.under("accounts-list") and "Last check" in page.under("accounts-list") and "account" not in page.under("rail").lower())
page = replay("accounts", "work", "address")
check("the address gives the organization and the project", "Organization north-demo, project Harbour" in page.under("flow-parsed"))
page = replay("accounts", "work", "scopes")
check("the scopes and the token page are shown", all(t in page.under("flow-body") for t in ("Work Items", "Code", "Build", "Identity", "Project and Team", "north-demo/_usersSettings/tokens")))
page = replay("accounts", "work", "pat")
check("the PAT is never in the accessibility tree", bool(page.get("flow-token")) and "made-up" not in json.dumps(page.all))
page = replay("accounts", "work", "access")
check("the check names the account and leaves write scopes untested", "sam.demo@example.com" in page.under("flow-identity") and "Not tested" in page.under("flow-access"))
for mark in ("summary", "still"):
    check(f"the summary waits for Cmd+Enter ({mark})", bool(replay("accounts", "work", mark).get("flow-summary")))
page = replay("accounts", "work", "done")
check("demo saves nothing", "nothing was saved" in page.under("notice") and bool(page.get("account-north-demo/sam.demo@example.com")))
check("a PAT near its expiry date is marked", "first expired" in tree("accounts-expiring").under("account"))

page = replay("fast-review", "review", "read")
check("V marks the file as read", "1 of 300 read" in page.under("read-count"))
check("N opens the next pull request", page.under("pr-title") != replay("fast-review", "review", "next").under("pr-title"))
check("? lists the keys", "unread file" in replay("fast-review", "review", "keys").under("keys-dialog"))
check("unsent work asks before the app quits", "1 work item with unsent changes" in tree("leave").under("leave-dialog"))

page = replay("home", "work", "home")
check("Cmd+1 opens Home with groups and the read time", bool(page.get("home-rows")) and bool(page.get("home-strip")) and bool(page.get("home-synced")))
check("Home shows a failed read and a retry", "503" in tree("home-error").under("home-error") and bool(tree("home-error").get("home-retry")))
page = replay("home", "work", "palette")
check("Cmd+K finds an ID in every org", all(org in page.under("palette-list") for org in ("north-demo", "river-demo", "summit-demo")))
check("Esc closes the palette", not replay("home", "work", "closed").get("palette-list"))
page = tree("settings")
check("settings show the commit emails and the write log", bool(page.get("settings-save")) and bool(page.get("write-log")))

page = tree("work-missing")
check("Missing plan names the missing fields", "MISSING" in page.under("work-list").upper() and "Remaining" in page.under("work-list") and "Missing plan" in page.under("filters"))
page = tree("work-filter-two")
check("a filter takes two values, and there is a tag filter", "State: 2" in page.under("filters") and "Tag:" in page.under("filters"))
check("a saved list says how old it is", "Saved list from" in tree("work-saved-list").under("sync"))
page = tree("work-errors-list")
check("each organization has one error with a token page and a retry", all(page.get(k) for k in ("error-0", "error-token-0", "error-retry-0", "error-last-0")) and "3 errors" in page.under("sync-errors"))
page = tree("inbox")
check("To review has no empty vote column and shows the age in days", "MY VOTE" not in page.under("inbox").upper() and any(re.fullmatch("[0-9]+ d", line) for line in page.lines("inbox")))
page = tree("review-new-push-file")
check("after a push the changed files are marked and can be filtered", bool(page.get("since")) and "NEW" in page.under("review").upper())
page = replay("fold", "review", "files")
check("F hides the files", bool(page.get("show-files")) and not page.get("hide-files"))
page = replay("fold", "review", "both")
check("both panes can be hidden", bool(page.get("show-files")) and bool(page.get("show-threads")))
page = replay("fold", "review", "back")
check("both panes come back", bool(page.get("hide-files")) and bool(page.get("hide-threads")))

page = tree("live-review")
check("a live review says that it sends", "Sends to Azure DevOps" in page.under("review-dialog") and not page.off("review-confirm"))
page = tree("live-unconfirmed")
check("a suggested account blocks the write until it is confirmed", bool(page.get("confirm-pen-0")) and page.off("review-confirm"))
page = tree("live-sending")
check("a running write shows Sending and cannot start twice", bool(page.get("sending")) and page.off("review-confirm"))
page = tree("live-unsure")
check("a write without a reply is checked first", "never writes it twice" in page.under("send-error") and "Check and send" in page.under("review-confirm"))
for scene, words in {
    "bulk-review": ("Writing as alex.demo@example.com", "Active → Closed"),
    "breakdown-review": ("Writing as alex.demo@example.com", "FE: export button", "BE: endpoint"),
    "item-comment-review": ("Writing as alex.demo@example.com", "ready to test"),
    "item-attach": ("Writing as alex.demo@example.com", "demo-before.png", "demo-after.png"),
    "pr-merge-review": ("Writing as robin.demo@example.com", "Squash", "Azure DevOps merges when these pass"),
    "pr-abandon": ("Writing as robin.demo@example.com", "Abandoned"),
    "pull-review": ("Writing as robin.demo@example.com", "feature/demo-export into main"),
}.items():
    text = tree(scene).under("plan-dialog")
    check(f"{scene} says what changes and as whom, and sends nothing", all(w in text for w in words) and "Demo: sends nothing" in text)
page = tree("pr-overview")
check("the overview shows the reviewers, policies, items and commits", all(page.get(k) for k in ("reviewer-0", "pr-checks", "pr-status", "pr-item-open", "reviewer-search")) and page.off("pr-complete"))
page = tree("create-required")
check("a field that the project needs is in the form", "Delivery team needs a value" in page.under("create-problem") and page.off("create-review-open"))

before, after = tree("work"), replay("scroll-table", "work", "end")
check("the table really scrolls", before.under("work-list") != after.under("work-list") and "Show calendar export in the weekly email\nActive\n26 Dec 09:00" not in after.under("work-list"))
before, after = tree("review"), replay("scroll-diff", "review", "end")
check("the diff really scrolls", "demo_005.py" in before.under("diff-pane") and "demo_005.py" not in after.under("diff-pane"))

for script, scene in (("scroll-table", "work"), ("scroll-diff", "review"), ("scroll-diff", "review-split")):
    frames(script, scene)

print(f"{len(FAILED)} failed" if FAILED else "all passed")
sys.exit(bool(FAILED))
