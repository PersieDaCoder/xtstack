//! Applying a verified XTStack update to the running copy of the app.
//!
//! The app calls [`stage_download`] to fetch and verify the release package for
//! the installed copy, then [`restart`] when the user asks to restart. A running
//! `.app` bundle, installer directory, or AppImage cannot replace itself while
//! it is executing, so [`restart`] validates the staged package and spawns a
//! small detached helper. The helper waits for this process to exit, swaps in
//! the new copy, and relaunches it.

use std::path::{Path, PathBuf};

use xtstack_core::settings::release_check::{
    Asset, CHECKSUMS_ASSET, CURRENT_VERSION, MAX_DOWNLOAD_BYTES, Package, checksum_for, download_asset, fetch_checksums, find_asset,
    is_newer,
};

/// How this copy of XTStack was installed, and therefore how it updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A macOS app bundle, e.g. `/Applications/XTStack.app`.
    MacApp { bundle: PathBuf },
    /// A Windows installation created by the setup executable.
    WindowsInstaller { dir: PathBuf, exe: PathBuf },
    /// A Linux AppImage.
    LinuxAppImage { appimage: PathBuf },
}

impl Target {
    /// Finds the update target for the running copy of XTStack.
    ///
    /// Returns a clear error when this copy cannot update itself, such as a
    /// development build, a portable Windows copy, or a Linux package install.
    pub fn detect() -> Result<Target, String> {
        detect_target()
    }

    /// The release package that updates this copy.
    pub fn package(&self) -> Package {
        match self {
            Target::MacApp { .. } => Package::MacApp,
            Target::WindowsInstaller { .. } => Package::WindowsInstaller,
            Target::LinuxAppImage { .. } => Package::LinuxAppImage(linux_package_arch()),
        }
    }
}

/// Returns the parent folder of `path`, or `.` when it has no usable parent.
fn parent_or_dot(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// Makes `path` absolute without resolving symlinks or touching the filesystem.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The processor name used in Linux AppImage asset names.
fn linux_package_arch() -> &'static str {
    if std::env::consts::ARCH == "aarch64" { "aarch64" } else { "x86_64" }
}

/// Downloads and verifies the release package for the running copy of XTStack.
///
/// The verified package is left on disk at the returned path:
/// - macOS and Windows: `data_dir/updates/<asset name>`
/// - Linux AppImage: a hidden sibling of the AppImage, so the eventual rename
///   stays on the same filesystem.
///
/// The caller passes the path returned here to [`restart`].
pub fn stage_download(data_dir: &Path, version: &str, assets: &[Asset]) -> Result<PathBuf, String> {
    let target = Target::detect()?;
    if !is_newer(version, CURRENT_VERSION) {
        return Err(format!("XTStack {version} is not newer than this copy."));
    }
    let name = target.package().asset_name(version);
    let asset = find_asset(assets, &name).ok_or_else(|| format!("The release has no package for this computer ({name})."))?;
    let sums_asset =
        find_asset(assets, CHECKSUMS_ASSET).ok_or_else(|| format!("The release does not include a {CHECKSUMS_ASSET} file."))?;
    let sums = fetch_checksums(sums_asset)?;
    let digest = checksum_for(&sums, &name).ok_or_else(|| format!("The release checksums do not list {name}."))?;
    if asset.size > MAX_DOWNLOAD_BYTES {
        return Err(format!("The update package {name} is too large to download."));
    }
    let dest = staging_destination(&target, data_dir, version, &name);
    std::fs::create_dir_all(parent_or_dot(&dest)).map_err(|error| format!("could not make the update folder ({error})"))?;
    match std::fs::remove_file(&dest) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("could not replace the previous update download ({error})")),
    }
    download_asset(&asset.url, &digest, &dest, MAX_DOWNLOAD_BYTES)?;
    Ok(dest)
}

/// Where a verified download for `target` is kept until [`restart`] applies it.
fn staging_destination(target: &Target, data_dir: &Path, version: &str, name: &str) -> PathBuf {
    match target {
        Target::MacApp { .. } | Target::WindowsInstaller { .. } => data_dir.join("updates").join(name),
        Target::LinuxAppImage { appimage } => appimage.with_file_name(format!(".xtstack-update-{version}-{name}")),
    }
}

/// Validates the staged update and starts a detached helper that applies it
/// once this process exits.
///
/// Returns `Ok(())` as soon as the helper is running; the caller should then
/// quit the app so the helper can replace it and relaunch. Any error is
/// returned before a helper is started, so a failed call never leaves one
/// behind.
pub fn restart(staged: &Path, version: &str) -> Result<(), String> {
    let target = Target::detect()?;
    let staged = absolute(staged);
    restart_target(target, &staged, version)
}

// ---------------------------------------------------------------------------
// Platform detection
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
fn detect_target() -> Result<Target, String> {
    let exe = std::env::current_exe()
        .map_err(|_| "This copy of XTStack cannot update itself. Download the update from the release page.".to_string())?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    mac_target_from_exe(&exe)
}

#[cfg(any(target_os = "macos", test))]
fn mac_target_from_exe(exe: &Path) -> Result<Target, String> {
    match mac_bundle_from_exe(exe) {
        Some(bundle) => Ok(Target::MacApp { bundle }),
        None => Err("This copy of XTStack cannot update itself. Download the update from the release page.".to_string()),
    }
}

/// Finds the `.app` bundle containing `exe`, requiring the executable to live
/// under `<bundle>/Contents/MacOS/`.
#[cfg(any(target_os = "macos", test))]
fn mac_bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    for ancestor in exe.ancestors() {
        let Some(name) = ancestor.file_name().and_then(|name| name.to_str()) else { continue };
        if !name.ends_with(".app") {
            continue;
        }
        let Ok(rest) = exe.strip_prefix(ancestor) else { continue };
        let mut parts = rest.components();
        let (
            Some(std::path::Component::Normal(contents)),
            Some(std::path::Component::Normal(macos)),
            Some(std::path::Component::Normal(_)),
        ) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if contents == std::ffi::OsStr::new("Contents") && macos == std::ffi::OsStr::new("MacOS") {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn detect_target() -> Result<Target, String> {
    let exe = std::env::current_exe()
        .map_err(|_| "This copy of XTStack is a portable copy and cannot update itself. Download the update from the release page and replace this folder yourself.".to_string())?;
    windows_target_from_exe(&exe)
}

/// Recognizes an installed Windows copy by the uninstaller next to the exe.
#[cfg(any(target_os = "windows", test))]
fn windows_target_from_exe(exe: &Path) -> Result<Target, String> {
    let dir = parent_or_dot(exe);
    if !dir.join("Uninstall.exe").is_file() {
        return Err(
            "This copy of XTStack is a portable copy and cannot update itself. Download the update from the release page and replace this folder yourself.".to_string(),
        );
    }
    Ok(Target::WindowsInstaller { dir: dir.to_path_buf(), exe: exe.to_path_buf() })
}

#[cfg(target_os = "linux")]
fn detect_target() -> Result<Target, String> {
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|path| !path.as_os_str().is_empty() && path.is_file());
    let Some(appimage) = appimage else {
        return Err("This copy of XTStack was installed as a package. Update it with your package manager or the release page.".to_string());
    };
    linux_arch(std::env::consts::ARCH)?;
    Ok(Target::LinuxAppImage { appimage })
}

#[cfg(any(target_os = "linux", test))]
fn linux_arch(arch: &str) -> Result<&'static str, String> {
    match arch {
        "aarch64" => Ok("aarch64"),
        "x86_64" => Ok("x86_64"),
        other => Err(format!(
            "This copy of XTStack cannot update itself on this processor ({other}). Download the update from the release page."
        )),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn detect_target() -> Result<Target, String> {
    Err("In-app updates are not supported on this system. Download the update from the release page.".to_string())
}

// ---------------------------------------------------------------------------
// Shared quoting helpers
// ---------------------------------------------------------------------------

/// Quotes `value` as one literal word for a POSIX shell.
#[cfg(any(unix, test))]
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Quotes a path as one literal word for a POSIX shell.
#[cfg(any(unix, test))]
fn shell_quote_path(path: &Path) -> String {
    shell_quote(&path.to_string_lossy())
}

/// Quotes `value` as a PowerShell single-quoted string literal.
#[cfg(any(windows, test))]
fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Quotes a path as a PowerShell single-quoted string literal.
#[cfg(any(windows, test))]
fn ps_quote_path(path: &Path) -> String {
    ps_quote(&path.to_string_lossy())
}

/// Writes an executable user-only helper script on Unix.
#[cfg(unix)]
fn write_helper_script(path: &Path, contents: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, contents).map_err(|error| format!("could not write the update helper ({error})"))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
        .map_err(|error| format!("could not prepare the update helper ({error})"))
}

// ---------------------------------------------------------------------------
// macOS apply
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
fn restart_target(target: Target, staged: &Path, version: &str) -> Result<(), String> {
    let Target::MacApp { bundle } = target else {
        return Err("The update target does not match this computer.".to_string());
    };
    if !staged.is_file() {
        return Err("The update download is missing. Download the update again from the release page.".to_string());
    }
    if !bundle.is_dir() {
        return Err("This copy of XTStack cannot replace its app bundle. Download the update from the release page.".to_string());
    }

    let work = parent_or_dot(staged).join(format!("xtstack-{version}-unpacked"));
    if work.symlink_metadata().is_ok() {
        let cleared = if work.is_dir() { std::fs::remove_dir_all(&work) } else { std::fs::remove_file(&work) };
        cleared.map_err(|error| format!("could not clear the previous update staging folder ({error})"))?;
    }

    let prepared = (|| -> Result<PathBuf, String> {
        let status = std::process::Command::new("/usr/bin/ditto")
            .arg("-x")
            .arg("-k")
            .arg(staged)
            .arg(&work)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|error| format!("could not unpack the update ({error})"))?;
        if !status.success() {
            return Err("The downloaded update could not be unpacked.".to_string());
        }
        let new_app = find_unpacked_app(&work)?;
        validate_bundle_version(&new_app, version)?;
        if !directory_is_writable(parent_or_dot(&bundle)) {
            return Err("This copy of XTStack cannot replace its app bundle. Download the update from the release page.".to_string());
        }
        Ok(new_app)
    })();
    let new_app = match prepared {
        Ok(new_app) => new_app,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&work);
            return Err(error);
        }
    };

    let pid = std::process::id();
    let script_path = work.join("xtstack-update.sh");
    let script = mac_update_script(pid, &bundle, &new_app, &work, staged, &script_path);
    if let Err(error) = write_helper_script(&script_path, &script) {
        let _ = std::fs::remove_dir_all(&work);
        return Err(error);
    }

    let mut command = std::process::Command::new("/bin/sh");
    command.arg(&script_path).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    match command.spawn() {
        Ok(_child) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_dir_all(&work);
            Err(format!("could not start the update helper ({error})"))
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn restart_target(_target: Target, _staged: &Path, _version: &str) -> Result<(), String> {
    Err("In-app updates are not supported on this system. Download the update from the release page.".to_string())
}

/// Locates the unpacked `.app` inside the staging work folder.
#[cfg(any(target_os = "macos", test))]
fn find_unpacked_app(work: &Path) -> Result<PathBuf, String> {
    let expected = work.join("XTStack.app");
    if expected.is_dir() {
        return Ok(expected);
    }
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(work) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_app = path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(".app"));
            if is_app && path.is_dir() {
                found.push(path);
            }
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        _ => Err("The downloaded update does not contain the XTStack app.".to_string()),
    }
}

/// Checks the downloaded bundle's `CFBundleShortVersionString` with `plutil`.
#[cfg(any(target_os = "macos", test))]
fn validate_bundle_version(new_app: &Path, version: &str) -> Result<(), String> {
    let plist = new_app.join("Contents").join("Info.plist");
    let output = std::process::Command::new("/usr/bin/plutil")
        .arg("-extract")
        .arg("CFBundleShortVersionString")
        .arg("raw")
        .arg("-o")
        .arg("-")
        .arg(&plist)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|error| format!("could not check the downloaded update ({error})"))?;
    let found = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || found.trim() != version {
        return Err(format!("The downloaded update is not XTStack {version}."));
    }
    Ok(())
}

/// Probes whether `dir` lets us create a file, without leaving the probe behind.
#[cfg(any(target_os = "macos", test))]
fn directory_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".xtstack-update-probe-{}", std::process::id()));
    let mut created = false;
    for attempt in 0..2 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
            Ok(file) => {
                drop(file);
                created = true;
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && attempt == 0 => {
                let _ = std::fs::remove_file(&probe);
            }
            Err(_) => break,
        }
    }
    if created {
        let _ = std::fs::remove_file(&probe);
    }
    created
}

/// The sibling name the old bundle is moved to while the new one is swapped in.
#[cfg(any(target_os = "macos", test))]
fn old_bundle_path(bundle: &Path, pid: u32) -> PathBuf {
    let mut path = bundle.as_os_str().to_os_string();
    path.push(format!(".xtstack-old-{pid}"));
    PathBuf::from(path)
}

/// Builds the macOS helper script. It waits for `pid`, swaps the bundle, and
/// relaunches it (or restores the old bundle if the swap fails).
#[cfg(any(target_os = "macos", test))]
fn mac_update_script(pid: u32, bundle: &Path, new_app: &Path, work: &Path, staged: &Path, script: &Path) -> String {
    let old_q = shell_quote_path(&old_bundle_path(bundle, pid));
    let bundle_q = shell_quote_path(bundle);
    let new_q = shell_quote_path(new_app);
    let work_q = shell_quote_path(work);
    let staged_q = shell_quote_path(staged);
    let script_q = shell_quote_path(script);
    format!(
        "#!/bin/sh\n\
# XTStack update helper. Waits for the app to exit, then swaps in the new bundle.\n\
while kill -0 {pid} 2>/dev/null; do\n\
    sleep 0.2\n\
done\n\
sleep 0.3\n\
\n\
old={old_q}\n\
bundle={bundle_q}\n\
new={new_q}\n\
work={work_q}\n\
staged={staged_q}\n\
script={script_q}\n\
\n\
rm -rf \"$old\"\n\
moved_old=0\n\
if [ ! -e \"$old\" ] && mv \"$bundle\" \"$old\"; then\n\
    moved_old=1\n\
    if mv \"$new\" \"$bundle\"; then\n\
        rm -rf \"$old\"\n\
        /usr/bin/open \"$bundle\"\n\
        rm -rf \"$work\"\n\
        rm -f \"$staged\"\n\
        rm -f \"$script\"\n\
        exit 0\n\
    fi\n\
fi\n\
if [ \"$moved_old\" = 1 ]; then\n\
    rm -rf \"$bundle\"\n\
    mv \"$old\" \"$bundle\"\n\
fi\n\
/usr/bin/open \"$bundle\"\n\
rm -rf \"$work\"\n\
rm -f \"$staged\"\n\
rm -f \"$script\"\n"
    )
}

// ---------------------------------------------------------------------------
// Windows apply
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
fn restart_target(target: Target, staged: &Path, version: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let Target::WindowsInstaller { exe, .. } = target else {
        return Err("The update target does not match this computer.".to_string());
    };
    if !staged.is_file() {
        return Err("The update download is missing. Download the update again from the release page.".to_string());
    }
    let staging_dir = parent_or_dot(staged).to_path_buf();
    let pid = std::process::id();
    let script_path = staging_dir.join(format!("xtstack-update-{pid}.ps1"));
    let script = windows_update_script(pid, staged, &exe, &staging_dir, &script_path);
    if let Err(error) = std::fs::write(&script_path, script.as_bytes()) {
        let _ = std::fs::remove_file(&script_path);
        return Err(format!("could not write the update helper for XTStack {version} ({error})"));
    }
    let mut command = std::process::Command::new("powershell.exe");
    command
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-WindowStyle")
        .arg("Hidden")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-File")
        .arg(&script_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(0x0000_0008 | 0x0000_0200);
    match command.spawn() {
        Ok(_child) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&script_path);
            Err(format!("could not start the update helper for XTStack {version} ({error})"))
        }
    }
}

/// Builds the Windows helper script. It waits for `pid`, runs the installer
/// silently, relaunches the app, and removes the staging files.
#[cfg(any(target_os = "windows", test))]
fn windows_update_script(pid: u32, staged: &Path, exe: &Path, staging_dir: &Path, script: &Path) -> String {
    let staged_q = ps_quote_path(staged);
    let exe_q = ps_quote_path(exe);
    let staging_q = ps_quote_path(staging_dir);
    let script_q = ps_quote_path(script);
    format!(
        "$ErrorActionPreference = 'SilentlyContinue'\n\
Wait-Process -Id {pid} -Timeout 120 -ErrorAction SilentlyContinue\n\
Start-Sleep -Milliseconds 300\n\
try {{\n\
    Start-Process -FilePath {staged_q} -ArgumentList '/S' -Wait -WindowStyle Hidden -ErrorAction SilentlyContinue\n\
}} catch {{}}\n\
Remove-Item -LiteralPath {staged_q} -Force -ErrorAction SilentlyContinue\n\
if (Test-Path -LiteralPath {exe_q}) {{\n\
    try {{\n\
        Start-Process -FilePath {exe_q} -ErrorAction SilentlyContinue\n\
    }} catch {{}}\n\
}}\n\
Remove-Item -LiteralPath {script_q} -Force -ErrorAction SilentlyContinue\n\
Remove-Item -LiteralPath {staging_q} -Recurse -Force -ErrorAction SilentlyContinue\n"
    )
}

// ---------------------------------------------------------------------------
// Linux AppImage apply
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
fn restart_target(target: Target, staged: &Path, version: &str) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let Target::LinuxAppImage { appimage } = target else {
        return Err("The update target does not match this computer.".to_string());
    };
    if !staged.is_file() {
        return Err("The update download is missing. Download the update again from the release page.".to_string());
    }
    let appimage = absolute(&appimage);
    let pid = std::process::id();
    let script_path = parent_or_dot(&appimage).join(format!(".xtstack-update-{pid}.sh"));
    let script = linux_update_script(pid, &appimage, staged, &script_path);
    if let Err(error) = write_helper_script(&script_path, &script) {
        let _ = std::fs::remove_file(&script_path);
        return Err(error);
    }
    let mut command = std::process::Command::new("/bin/sh");
    command
        .arg(&script_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0);
    match command.spawn() {
        Ok(_child) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&script_path);
            Err(format!("could not start the update helper for XTStack {version} ({error})"))
        }
    }
}

/// Builds the Linux AppImage helper script. It waits for `pid`, makes the
/// staged AppImage executable, moves it over the old one, and execs it.
#[cfg(any(target_os = "linux", test))]
fn linux_update_script(pid: u32, appimage: &Path, staged: &Path, script: &Path) -> String {
    let appimage_q = shell_quote_path(appimage);
    let staged_q = shell_quote_path(staged);
    let script_q = shell_quote_path(script);
    format!(
        "#!/bin/sh\n\
# XTStack update helper. Waits for the app to exit, then replaces the AppImage.\n\
while kill -0 {pid} 2>/dev/null; do\n\
    sleep 0.2\n\
done\n\
sleep 0.3\n\
if chmod 755 {staged_q} && mv -f {staged_q} {appimage_q}; then\n\
    rm -f {script_q}\n\
    exec {appimage_q} >/dev/null 2>&1\n\
else\n\
    rm -f {staged_q}\n\
    rm -f {script_q}\n\
fi\n"
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let unique = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("xtstack-updater-{}-{tag}-{unique}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp dir");
            TempDir { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn mac_bundle_is_found_under_contents_macos() {
        let bundle = PathBuf::from("/Applications/XTStack.app");
        let exe = bundle.join("Contents").join("MacOS").join("xtstack-gui");
        assert_eq!(mac_bundle_from_exe(&exe), Some(bundle.clone()));
        assert_eq!(mac_target_from_exe(&exe), Ok(Target::MacApp { bundle }));

        let spaced = Path::new("/Applications/My Apps/XTStack Pro.app/Contents/MacOS/xtstack-gui");
        assert_eq!(mac_bundle_from_exe(spaced), Some(PathBuf::from("/Applications/My Apps/XTStack Pro.app")));
    }

    #[test]
    fn mac_detection_rejects_paths_outside_contents_macos() {
        assert_eq!(mac_bundle_from_exe(Path::new("/usr/local/bin/xtstack")), None);
        assert_eq!(mac_bundle_from_exe(Path::new("/Applications/XTStack.app/xtstack")), None);
        assert_eq!(mac_bundle_from_exe(Path::new("/Applications/XTStack.app/Contents/Resources/xtstack")), None);
        assert_eq!(mac_bundle_from_exe(Path::new("/Applications/XTStack.app/Contents/MacOS")), None);
        let error = mac_target_from_exe(Path::new("/usr/local/bin/xtstack")).unwrap_err();
        assert_eq!(error, "This copy of XTStack cannot update itself. Download the update from the release page.");
    }

    #[test]
    fn mac_detection_picks_the_innermost_bundle() {
        let inner = PathBuf::from("/Applications/Outer.app/Contents/MacOS/Inner.app");
        let exe = inner.join("Contents").join("MacOS").join("xtstack-gui");
        assert_eq!(mac_bundle_from_exe(&exe), Some(inner));
    }

    #[test]
    fn windows_detection_requires_an_uninstaller() {
        let dir = TempDir::new("win-installed");
        let exe = dir.path().join("XTStack.exe");
        std::fs::write(&exe, b"exe").unwrap();
        let error = windows_target_from_exe(&exe).unwrap_err();
        assert!(error.contains("portable copy"), "{error}");
        assert!(error.contains("release page"), "{error}");

        std::fs::write(dir.path().join("Uninstall.exe"), b"uninstaller").unwrap();
        assert_eq!(windows_target_from_exe(&exe), Ok(Target::WindowsInstaller { dir: dir.path().to_path_buf(), exe }));
    }

    #[test]
    fn linux_arch_is_limited_to_release_arches() {
        assert_eq!(linux_arch("x86_64"), Ok("x86_64"));
        assert_eq!(linux_arch("aarch64"), Ok("aarch64"));
        assert!(linux_arch("riscv64").is_err());
        assert!(linux_arch("arm").is_err());
    }

    #[test]
    fn package_maps_each_target_and_asset_name() {
        let mac = Target::MacApp { bundle: PathBuf::from("/Applications/XTStack.app") };
        assert_eq!(mac.package(), Package::MacApp);
        assert_eq!(mac.package().asset_name("0.2.0"), "xtstack-0.2.0-macos-universal.zip");

        let windows = Target::WindowsInstaller { dir: PathBuf::from("/x"), exe: PathBuf::from("/x/XTStack.exe") };
        assert_eq!(windows.package(), Package::WindowsInstaller);
        assert_eq!(windows.package().asset_name("0.2.0"), "xtstack-0.2.0-windows-x86_64-setup.exe");

        let expected = if std::env::consts::ARCH == "aarch64" { "aarch64" } else { "x86_64" };
        let linux = Target::LinuxAppImage { appimage: PathBuf::from("/home/u/XTStack.AppImage") };
        assert_eq!(linux.package(), Package::LinuxAppImage(expected));
        assert_eq!(linux.package().asset_name("0.2.0"), format!("xtstack-0.2.0-linux-{expected}.AppImage"));
    }

    #[test]
    fn staging_destination_keeps_linux_updates_beside_the_appimage() {
        let data = Path::new("/home/u/.local/share/xtstack");
        let mac_name = "xtstack-0.2.0-macos-universal.zip";
        let mac = Target::MacApp { bundle: PathBuf::from("/Applications/XTStack.app") };
        assert_eq!(staging_destination(&mac, data, "0.2.0", mac_name), data.join("updates").join(mac_name));

        let win_name = "xtstack-0.2.0-windows-x86_64-setup.exe";
        let windows = Target::WindowsInstaller { dir: PathBuf::from("/x"), exe: PathBuf::from("/x/XTStack.exe") };
        assert_eq!(staging_destination(&windows, data, "0.2.0", win_name), data.join("updates").join(win_name));

        let linux_name = "xtstack-0.2.0-linux-x86_64.AppImage";
        let appimage = Path::new("/home/u/Apps/XTStack.AppImage");
        let linux = Target::LinuxAppImage { appimage: appimage.to_path_buf() };
        assert_eq!(
            staging_destination(&linux, data, "0.2.0", linux_name),
            PathBuf::from("/home/u/Apps/.xtstack-update-0.2.0-xtstack-0.2.0-linux-x86_64.AppImage")
        );
    }

    #[test]
    fn shell_quoting_keeps_paths_as_single_literals() {
        assert_eq!(shell_quote("plain"), "'plain'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("/Applications/My App.app"), "'/Applications/My App.app'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(shell_quote("$HOME; `id`"), "'$HOME; `id`'");
        assert_eq!(shell_quote_path(Path::new("/tmp/a b's.app")), "'/tmp/a b'\\''s.app'");
    }

    #[cfg(unix)]
    #[test]
    fn shell_quoting_round_trips_through_sh() {
        for value in
            ["plain", "/Applications/My App.app", "it's", "$HOME $(touch /tmp/xtstack-should-not-exist) `id`", "line one\nline two"]
        {
            let script = format!("printf '%s' {}", shell_quote(value));
            let output = std::process::Command::new("/bin/sh").arg("-c").arg(&script).output().expect("run /bin/sh");
            assert!(output.status.success(), "sh failed for {value:?}");
            assert_eq!(String::from_utf8_lossy(&output.stdout), value);
        }
    }

    #[test]
    fn powershell_quoting_doubles_single_quotes() {
        assert_eq!(ps_quote("plain"), "'plain'");
        assert_eq!(ps_quote("O'Brien"), "'O''Brien'");
        assert_eq!(ps_quote(r"C:\Users\O'Brien\XTStack.exe"), r"'C:\Users\O''Brien\XTStack.exe'");
        assert_eq!(ps_quote("$env:TEMP; `whoami`"), "'$env:TEMP; `whoami`'");
        assert_eq!(ps_quote_path(Path::new(r"C:\Program Files\XTStack's\XTStack.exe")), r"'C:\Program Files\XTStack''s\XTStack.exe'");
    }

    #[test]
    fn mac_script_quotes_paths_and_waits_for_the_process() {
        let bundle = Path::new("/Applications/My Apps/XTStack's.app");
        let work = Path::new("/tmp/data/xtstack-0.2.0-unpacked");
        let new_app = work.join("XTStack.app");
        let staged = Path::new("/tmp/data/updates/xtstack-0.2.0-macos-universal.zip");
        let script_path = work.join("xtstack-update.sh");
        let script = mac_update_script(4242, bundle, &new_app, work, staged, &script_path);
        assert!(script.contains("while kill -0 4242 2>/dev/null; do"), "{script}");
        assert!(script.contains("sleep 0.3"), "{script}");
        assert!(script.contains("old='/Applications/My Apps/XTStack'\\''s.app.xtstack-old-4242'"), "{script}");
        assert!(script.contains("bundle='/Applications/My Apps/XTStack'\\''s.app'"), "{script}");
        assert!(script.contains("new='/tmp/data/xtstack-0.2.0-unpacked/XTStack.app'"), "{script}");
        assert!(script.contains("rm -rf \"$old\""), "{script}");
        assert!(script.contains("/usr/bin/open \"$bundle\""), "{script}");
        assert!(script.contains("rm -rf \"$work\""), "{script}");
        assert!(script.contains("rm -f \"$staged\""), "{script}");
        assert!(script.contains("rm -f \"$script\""), "{script}");
        assert_eq!(old_bundle_path(bundle, 4242), PathBuf::from("/Applications/My Apps/XTStack's.app.xtstack-old-4242"));
    }

    #[test]
    fn linux_script_replaces_and_relaunches_the_appimage() {
        let appimage = Path::new("/home/u/My Apps/XTStack's.AppImage");
        let staged = Path::new("/home/u/My Apps/.xtstack-update-0.2.0-xtstack-0.2.0-linux-x86_64.AppImage");
        let script_path = Path::new("/home/u/My Apps/.xtstack-update-777.sh");
        let script = linux_update_script(777, appimage, staged, script_path);
        assert!(script.contains("while kill -0 777 2>/dev/null; do"), "{script}");
        assert!(script.contains("sleep 0.3"), "{script}");
        assert!(script.contains("chmod 755 '/home/u/My Apps/.xtstack-update-0.2.0-xtstack-0.2.0-linux-x86_64.AppImage'"), "{script}");
        assert!(script.contains("mv -f "), "{script}");
        assert!(script.contains("exec '/home/u/My Apps/XTStack'\\''s.AppImage' >/dev/null 2>&1"), "{script}");
        assert!(script.contains("rm -f '/home/u/My Apps/.xtstack-update-777.sh'"), "{script}");
    }

    #[test]
    fn windows_script_waits_installs_silently_and_relaunches() {
        let staged = Path::new(r"C:\Users\O'Brien\AppData\Local\XTStack\updates\xtstack-0.2.0-windows-x86_64-setup.exe");
        let exe = Path::new(r"C:\Program Files\XTStack's\XTStack.exe");
        let staging_dir = Path::new(r"C:\Users\O'Brien\AppData\Local\XTStack\updates");
        let script_path = staging_dir.join("xtstack-update-555.ps1");
        let script = windows_update_script(555, staged, exe, staging_dir, &script_path);
        assert!(script.contains("Wait-Process -Id 555 -Timeout 120 -ErrorAction SilentlyContinue"), "{script}");
        assert!(script.contains("Start-Sleep -Milliseconds 300"), "{script}");
        assert!(
            script.contains(
                r"Start-Process -FilePath 'C:\Users\O''Brien\AppData\Local\XTStack\updates\xtstack-0.2.0-windows-x86_64-setup.exe' -ArgumentList '/S' -Wait -WindowStyle Hidden"
            ),
            "{script}"
        );
        assert!(script.contains(r"if (Test-Path -LiteralPath 'C:\Program Files\XTStack''s\XTStack.exe')"), "{script}");
        assert!(script.contains(r"Start-Process -FilePath 'C:\Program Files\XTStack''s\XTStack.exe'"), "{script}");
        assert!(script.contains(&format!("Remove-Item -LiteralPath {} -Force", ps_quote_path(&script_path))), "{script}");
        assert!(script.contains(&format!("Remove-Item -LiteralPath {} -Recurse -Force", ps_quote_path(staging_dir))), "{script}");
    }

    #[cfg(unix)]
    #[test]
    fn generated_shell_helpers_parse() {
        let dir = TempDir::new("parse");
        let work = dir.path().join("xtstack-0.2.0-unpacked");
        let bundle = dir.path().join("Applications/My Apps/XTStack's.app");
        let mac = mac_update_script(
            999,
            &bundle,
            &work.join("XTStack.app"),
            &work,
            &dir.path().join("staged's.zip"),
            &work.join("xtstack-update.sh"),
        );
        assert_shell_parses(&mac);

        let linux = linux_update_script(
            999,
            &dir.path().join("Apps/XTStack's.AppImage"),
            &dir.path().join(".xtstack-update-0.2.0-xtstack-0.2.0-linux-x86_64.AppImage"),
            &dir.path().join("Apps/.xtstack-update-999.sh"),
        );
        assert_shell_parses(&linux);
    }

    #[cfg(unix)]
    fn assert_shell_parses(script: &str) {
        let dir = TempDir::new("sh-parse");
        let path = dir.path().join("helper.sh");
        std::fs::write(&path, script).unwrap();
        let output = std::process::Command::new("/bin/sh").arg("-n").arg(&path).output().expect("run /bin/sh -n");
        assert!(output.status.success(), "script should parse:\n{script}\n{}", String::from_utf8_lossy(&output.stderr));
    }

    #[test]
    fn unpacked_app_prefers_xtstack_and_accepts_a_single_other_app() {
        let dir = TempDir::new("unpacked");
        assert!(find_unpacked_app(dir.path()).is_err());

        let work = dir.path().join("work");
        std::fs::create_dir_all(work.join("XTStack.app")).unwrap();
        std::fs::create_dir_all(work.join("Something Else.app")).unwrap();
        assert_eq!(find_unpacked_app(&work).unwrap(), work.join("XTStack.app"));

        let other = dir.path().join("other");
        std::fs::create_dir_all(other.join("XTStack Beta.app")).unwrap();
        assert_eq!(find_unpacked_app(&other).unwrap(), other.join("XTStack Beta.app"));

        let many = dir.path().join("many");
        std::fs::create_dir_all(many.join("One.app")).unwrap();
        std::fs::create_dir_all(many.join("Two.app")).unwrap();
        assert!(find_unpacked_app(&many).is_err());

        let not_dir = dir.path().join("not-dir");
        std::fs::create_dir_all(&not_dir).unwrap();
        std::fs::write(not_dir.join("NotAnApp.app"), b"not a dir").unwrap();
        assert!(find_unpacked_app(&not_dir).is_err());
    }

    #[test]
    fn writable_probe_creates_and_removes_its_file() {
        let dir = TempDir::new("probe");
        assert!(directory_is_writable(dir.path()));
        let leftovers: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
        assert!(leftovers.is_empty(), "probe file should be removed");
        assert!(!directory_is_writable(&dir.path().join("missing")));
    }

    #[cfg(unix)]
    #[test]
    fn helper_script_is_written_executable_only_for_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new("helper-mode");
        let path = dir.path().join("helper.sh");
        write_helper_script(&path, "#!/bin/sh\nexit 0\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "#!/bin/sh\nexit 0\n");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn bundle_version_must_match_the_release() {
        let dir = TempDir::new("bundle-version");
        let app = dir.path().join("XTStack.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        let plist = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleShortVersionString</key>
    <string>0.2.0</string>
</dict>
</plist>
"#;
        std::fs::write(app.join("Contents").join("Info.plist"), plist).unwrap();
        assert!(validate_bundle_version(&app, "0.2.0").is_ok());
        let error = validate_bundle_version(&app, "0.3.0").unwrap_err();
        assert_eq!(error, "The downloaded update is not XTStack 0.3.0.");
    }
}
