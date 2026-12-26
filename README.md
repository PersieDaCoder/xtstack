# XTStack

A native desktop app for Azure DevOps work items and pull requests, across several accounts and organizations at the same time. Written in Rust with [Rune](https://github.com/anomalyco/rune). No browser engine inside.

![Home](screenshots/home.png)

## XTStack compared with Azure DevOps in a browser

**Resources.** Measured on one Mac: Apple M4 (10 cores), 16 GB RAM, macOS.

| Resource | Whole computer | XTStack | Azure DevOps in a browser |
|---|---|---|---|
| RAM | 16 GB | **199 MB** | 933 MB (9 processes, one tab) |
| CPU at idle | 10 cores | about 2.5% of one core | not measured |
| Disk | 460 GB | 100 MB (macOS app, both processor types) | no installation |

> [!NOTE]
> This is one reading of each, not a benchmark. XTStack ran with its demo data (10,000 work items). The browser was a new Chromium profile with one tab: the work item list of a public project, not signed in. Your numbers will be different.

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
