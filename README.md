# XTStack

A native desktop app for Azure DevOps work items and pull requests, across several accounts and organizations at the same time. Written in Rust with [Rune](https://github.com/anomalyco/rune). No browser engine inside.

![Home](screenshots/home.png)

## XTStack compared with Azure DevOps in a browser

**Resources.** Measured on one Mac: Apple M4, 10 cores, 16 GB RAM, macOS 27.0 (26A428). XTStack 0.1.0 release build (universal), with 10,000 demo work items. Azure DevOps in Helium (Chromium 159), in a new profile, headed, not signed in, on the public project `dnceng/public`.

Each number is the median of 5 runs. The range (lowest to highest run) is in brackets. MB means 1,048,576 bytes, as `footprint` shows it. Disk sizes are single readings.

| Resource | Whole computer | XTStack | Azure DevOps in a browser |
|---|---|---|---|
| Used RAM, whole computer | 16 GB installed; 9,314 MB used with no test app (9,302 to 9,392) | 9,513 MB used at idle (9,452 to 9,580) | 9,942 MB used at idle (9,477 to 10,157) |
| RAM of the app, after start | not applicable | 142 MB (142 to 151) | 613 MB (496 to 1,065) |
| RAM of the app, idle | not applicable | 81 MB (80 to 82) | 458 MB (453 to 926) |
| RAM of the app, after real use | not applicable | 177 MB (177 to 178) | 921 MB (907 to 951) |
| CPU at idle (100% = one core) | 5.6% busy with no test app (5.3 to 6.7) | 0.0% (0.0 to 0.0) | 1.1% (1.0 to 1.7) |
| CPU while scrolling | 12.1% busy during the XTStack flow (10.6 to 12.6) | 19.1% during an 8.2 s flow of screens and scrolling (18.6 to 19.2) | 22.9% during 6 s of wheel scrolling (22.5 to 23.5) |
| Frame interval while scrolling | not applicable | not measured (see below) | median 16.7 ms, 95th percentile 33.2 ms, 7 frames over 33 ms per run (3 to 9) |
| Threads | not applicable | 7 (7 to 8) | 156 (155 to 156) |
| Processes | not applicable | 1 | 9 (8 to 9) at start |
| Time from start to usable | not applicable | window shown after 0.24 s (0.24 to 0.27) | 6.8 s (6.7 to 6.9) until 7 work items show |
| Installed size on disk | not applicable | 100 MB (XTStack.app) | nothing to install; Helium is already on the Mac (331 MB) |
| Download size | not applicable | 54 MB disk image (57 MB decimal) | nothing to download; the first load received 3.6 MB and sent 2.6 MB |
| Disk after real use: settings and cache | not applicable | settings folder 4 KB | profile 44 MB, of which cache 17 MB |
| Network for a first load | not applicable | 0 bytes (demo data makes no network calls) | 3.6 MB received, 2.6 MB sent |

**One blank tab, for comparison.** The same browser with one blank tab and no page.

| Resource | Browser with one blank tab |
|---|---|
| RAM at start | 789 MB (218 to 921) |
| RAM at idle | 748 MB (709 to 769) |
| Processes at start | 7 (5 to 7) |
| Threads at idle | 146 (143 to 146) |
| CPU at idle | 0.7% (0.7 to 1.0) |
| Time until the blank tab is ready | 0.34 s (0.32 to 0.40) |
| Network | 6.5 KB received |

> [!NOTE]
> - This is a public project, not signed in. Extensions, other tabs and other windows add to the browser numbers. The test profile has no extensions.
> - The browser numbers are states, not a clean page cost. In the blank-tab runs, one renderer process of 520 to 580 MB stayed alive. In the Azure DevOps runs, that process was still alive at idle in 2 of 5 runs. We did not find the cause. So the idle RAM of the page has a wide range, and subtracting the blank tab does not give a fair page cost. The RAM after real use (907 to 951 MB) is the most stable number.
> - The processes at start of the blank tab are 5 in one run because that reading was taken before all processes had started.
> - XTStack ran with demo data and no network. Live data was not measured.
> - Whole-computer numbers include every other app that was running.

**Not measured**

- **XTStack frame time while scrolling.** The release build's headless capture (`--scene`, `--script`, `--snap`) opened the normal window and did not finish. The frame stats in `snaps/verify.py` need a debug build, and that script must not run on a release build. The window does not show frame time. We report CPU instead.
- **XTStack with live data.** The benchmark uses `--demo` only.
- **Azure DevOps pull request list.** The Repos page sends anonymous visitors to a sign-in page, and the repository names we tried returned 404. We did not sign in.

**How we measured**

- Build: `scripts/package-macos.sh` (universal).
- Machine and disk: `scripts/benchmark.sh machine` and `disk`. Sizes come from `du -sk` and file size.
- XTStack: `open -n dist/XTStack.app --args --demo`. Start time is the `open` call until System Events sees a window. Memory is the sum of `footprint` over the app's processes. CPU and threads come from `top -l 2`, second sample. The use flow presses Cmd+2 to Cmd+5 and sends wheel events for about 8 s.
- Browser: `dev-browser -b xtbench --headed` with a new profile for each run. The flow opens the public work item list, two work items, then scrolls one work item for 6 s. Memory is the sum of `footprint` over the processes of that profile. Network is the `nettop` byte counter before and after the list load. Frame intervals come from `requestAnimationFrame` in the page.
- Whole computer: `vm_stat` (active, wired and compressed pages) and the CPU line of `top`.
- Runs: 5 per number, from one run of `scripts/benchmark.sh all 5`. Raw results go to `docs/benchmark/results.tsv` (git-ignored).

**Download sizes**

| Package | Size |
|---|---|
| Windows installer | about 20 MB |
| Linux packages | about 25 to 28 MB |
| macOS disk image (Apple silicon and Intel) | about 57 MB |

**Features**

| Task | XTStack | Browser |
|---|---|---|
| Work items from several organizations in one list | Yes | No |
| Several accounts signed in at the same time | Yes | One per browser profile |
| Home screen: your PRs, reviews, gaps and news | Yes | Partly, per organization |
| Create, edit, comment, delete work items | Yes | Yes |
| Sprint backlog and taskboard | Yes | Yes |
| Queries | Yes, saved on your computer | Yes, shared with the team |
| Pull request review, vote, merge | Yes | Yes |
| Boards outside a sprint, capacity, pipelines, wiki, test plans | **No** | Yes |

## Download and install

Get the files from the [Releases page](https://github.com/PersieDaCoder/xtstack/releases/latest). `SHA256SUMS` lists the checksums.

### Windows 10 and 11 (64-bit)

Run `xtstack-<version>-windows-x86_64-setup.exe`. It needs no administrator rights and adds a Start menu entry, a desktop shortcut and an uninstaller. A portable `.zip` is also available.

The files are not signed, so SmartScreen can stop the first start. Select **More info**, then **Run anyway**.

### macOS 13 or later

Open the `.dmg` and drag **XTStack** to **Applications**. The app is not notarized by Apple, so macOS stops the first start. Open **System Settings > Privacy & Security** and select **Open Anyway**, or run:

```bash
xattr -dr com.apple.quarantine "/Applications/XTStack.app"
```

### Linux (x86_64 and arm64)

Debian 12, Ubuntu 22.04 or later:

```bash
sudo apt install ./xtstack-*-linux-x86_64.deb
```

Fedora:

```bash
sudo dnf install ./xtstack-*-linux-x86_64.rpm
```

openSUSE Tumbleweed:

```bash
sudo zypper install --allow-unsigned-rpm ./xtstack-*-linux-x86_64.rpm
```

Arch:

```bash
sudo pacman -U ./xtstack-*-linux-x86_64.pkg.tar.zst
```

Any other distribution, with the AppImage:

```bash
chmod +x xtstack-*-linux-x86_64.AppImage
./xtstack-*-linux-x86_64.AppImage
```

A `.tar.gz` with `install.sh` is also available. Linux needs glibc 2.35 or later (not RHEL 9), a Vulkan driver, and a Secret Service (GNOME Keyring or KWallet) to save your PATs.

## First start

1. Open the app and add your organization.
2. Create a personal access token (PAT) in Azure DevOps with these scopes.
3. Paste it, select your projects and save.

| Scope | Select | Used for |
|---|---|---|
| Work Items | Read & write | My work, Sprint, Query |
| Code | Read & write | Pull requests |
| Build | Read | Pull request checks |
| Identity | Read | The name of the account |
| Project and Team | Read | The list of projects and teams |

PATs are kept only in the system credential store: Keychain, Windows Credential Manager or Secret Service. To try the app without an account, start it with `--demo`.

## Current limits

> [!WARNING]
> Version 0.1.0. Saving from the screens is tested with fake data only. Make your first change of each kind on a test item or a test pull request.

- Lists are read again in full every 2 minutes.
- My work lists only items assigned to you. Use Query, Sprint, an ID or a URL for others.
- A pull request with your commits shows only if you are also its author or a reviewer.
- A deleted work item can be restored only from the message that appears after the delete.

## Screens

![My work](screenshots/work-selected.png)
![Pull request review](screenshots/review-split.png)
![Sprint taskboard](screenshots/sprint-taskboard.png)

The screenshots show demo data.

## Build from source

```bash
cargo run -p xtstack-app -- --demo
cargo test --workspace
```

Packages:

```bash
scripts/package-macos.sh
scripts/package-windows.sh
scripts/linux-docker.sh package x86_64
```

A tag such as `v0.1.0` builds all packages in GitHub Actions and publishes a release.

Third-party software: [THIRD-PARTY.md](THIRD-PARTY.md).
