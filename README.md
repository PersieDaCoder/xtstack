# XTStack

A native desktop app for Azure DevOps work items and pull requests, across several accounts and organizations at the same time. Written in Rust with [Rune](https://github.com/anomalyco/rune). No browser engine inside.

![Home](screenshots/home.png)

## XTStack compared with Azure DevOps in a browser

| Metric | XTStack | Azure DevOps in a browser |
|---|---|---|
| RAM at idle | 81 MB | 458 MB |
| RAM after real use | 177 MB | 921 MB |
| CPU at idle | 0.0% | 1.1% |
| Time from start to usable | 0.24 s | 6.8 s |
| Installed size | 100 MB | nothing to install |

Measured on one Mac: Apple M4, 16 GB RAM, macOS 27.0. Medians of 5 runs. XTStack ran the 0.1.0 release build with 10,000 demo work items and no network. Azure DevOps ran in Helium (Chromium 159), a new profile, not signed in, on the public project `dnceng/public`. Run `scripts/benchmark.sh all 5` to reproduce.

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

A tag such as `v0.1.0` publishes a release from GitHub Actions.

Third-party software: [THIRD-PARTY.md](THIRD-PARTY.md).
