//! New versions: ask GitHub for the latest release, download it and put it in place of the
//! running program. The new version starts the next time the program is opened.
//!
//! Everything runs on a background thread and fails silently: no network, no release or a
//! folder that cannot be written simply leaves the program as it is.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/mihaelrodek/HotWing/releases/latest";
/// Downloads are taken only from the releases of the project.
const DOWNLOADS: &str = "https://github.com/mihaelrodek/HotWing/releases/download/";
pub const RELEASES_PAGE: &str = "https://github.com/mihaelrodek/HotWing/releases/latest";
/// No release file is near this size; a larger answer is not a release.
const MAX_BYTES: u64 = 200 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum State {
    /// nothing to show: not checked, up to date, or the check failed
    #[default]
    Idle,
    /// a check asked for by the user is running
    Checking,
    /// a check asked for by the user found nothing newer than this version
    UpToDate(String),
    /// a check asked for by the user could not reach the release list
    Failed,
    /// a newer version is being downloaded
    Downloading(String),
    /// the newer version is in place; it runs after a restart
    Installed(String),
    /// a newer version exists but could not be put in place: the user gets the download page
    Available(String),
}

#[derive(Clone, Default)]
pub struct Updater {
    state: Arc<Mutex<State>>,
}

impl Updater {
    pub fn state(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Check on a background thread; `ctx` is asked to redraw when the state changes.
    pub fn start(&self, ctx: egui::Context) {
        self.run(ctx, false);
    }

    /// The check the user asked for (Help menu): as `start`, but it also says that it is
    /// checking, that the program is up to date, or that the check failed. A build from a
    /// build folder is never replaced: it only gets the link to the download page.
    pub fn check_now(&self, ctx: egui::Context) {
        // a check or a download already runs, or the new version is already in place
        if matches!(self.state(), State::Checking | State::Downloading(_) | State::Installed(_)) {
            return;
        }
        // set here, not in the thread: the caller must not see the answer of an earlier check
        if let Ok(mut g) = self.state.lock() {
            *g = State::Checking;
        }
        self.run(ctx, true);
    }

    fn run(&self, ctx: egui::Context, manual: bool) {
        let state = self.state.clone();
        let set = move |s: State| {
            if let Ok(mut g) = state.lock() {
                *g = s;
            }
            ctx.request_repaint();
        };
        std::thread::spawn(move || {
            remove_leftover();
            if manual {
                set(State::Checking);
            }
            let Ok(release) = latest_release() else {
                if manual {
                    set(State::Failed);
                }
                return;
            };
            if !is_newer(&release.version, &current_version()) {
                if manual {
                    set(State::UpToDate(current_version()));
                }
                return;
            }
            if manual && is_dev_build() && std::env::var("HOTWING_UPDATE_FROM").is_err() {
                set(State::Available(release.version));
                return;
            }
            set(State::Downloading(release.version.clone()));
            match install(&release) {
                Ok(()) => set(State::Installed(release.version)),
                Err(_) => set(State::Available(release.version)),
            }
        });
    }
}

/// The version built into the program: the release tag for a release build, else the version
/// in Cargo.toml (see `build.rs`).
pub const VERSION: &str = env!("HOTWING_VERSION");

/// The version of the running program. `HOTWING_UPDATE_FROM` replaces it, to try an update
/// without waiting for a newer release.
fn current_version() -> String {
    std::env::var("HOTWING_UPDATE_FROM").ok().filter(|v| parse_version(v).is_some()).unwrap_or_else(|| VERSION.to_string())
}

/// True when the program runs from a build folder (`target/release`, `target/debug`): a
/// developer's build must not be replaced by a download.
pub fn is_dev_build() -> bool {
    std::env::current_exe().map(|p| p.components().any(|c| c.as_os_str() == "target")).unwrap_or(true)
}

struct Release {
    version: String,
    url: String,
}

/// "v1.2.3" or "1.2.3" as numbers; `None` for anything else (a pre-release is not offered).
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let mut it = s.trim().trim_start_matches('v').split('.');
    let v = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    if it.next().is_some() { None } else { Some(v) }
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// The release file for this system, as named by `.github/workflows/release.yml`.
pub fn asset_name(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("windows", "x86_64") => "hotwing-windows-x64.zip",
        ("windows", "aarch64") => "hotwing-windows-arm64.zip",
        ("macos", "aarch64") => "hotwing-macos-apple-silicon.zip",
        ("macos", "x86_64") => "hotwing-macos-intel.zip",
        ("linux", "x86_64") => "hotwing-linux-x64.tar.gz",
        ("linux", "aarch64") => "hotwing-linux-arm64.tar.gz",
        _ => return None,
    })
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(300)).user_agent(concat!("HotWing/", env!("CARGO_PKG_VERSION"))).build()
}

/// Pick the version and the download for this system out of GitHub's answer.
fn release_from_json(text: &str, os: &str, arch: &str) -> Result<Release, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if json["draft"].as_bool() == Some(true) || json["prerelease"].as_bool() == Some(true) {
        return Err("not a final release".into());
    }
    let tag = json["tag_name"].as_str().ok_or("no tag")?;
    let (a, b, c) = parse_version(tag).ok_or("tag is not a version")?;
    let name = asset_name(os, arch).ok_or("no download for this system")?;
    let url = json["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["name"].as_str() == Some(name)))
        .and_then(|x| x["browser_download_url"].as_str())
        .filter(|u| u.starts_with(DOWNLOADS))
        .ok_or("no download in the release")?;
    Ok(Release { version: format!("{a}.{b}.{c}"), url: url.to_string() })
}

fn latest_release() -> Result<Release, String> {
    let text = agent().get(LATEST).set("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
    release_from_json(&text, std::env::consts::OS, std::env::consts::ARCH)
}

/// The file left beside the program by the last update on Windows (a running program can be
/// renamed there, not deleted).
fn leftover(exe: &Path) -> PathBuf {
    exe.with_extension("old")
}

fn remove_leftover() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(leftover(&exe));
    }
}

fn install(release: &Release) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let dir = exe.parent().ok_or("no folder")?.to_path_buf();
    // work beside the program: same disk, so the last step is a rename, and it shows at once
    // whether the folder can be written
    let work = dir.join(".hotwing-update");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = install_in(release, &exe, &work);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn install_in(release: &Release, exe: &Path, work: &Path) -> Result<(), String> {
    let archive = work.join(if release.url.ends_with(".zip") { "download.zip" } else { "download.tar.gz" });
    let mut bytes = Vec::new();
    agent().get(&release.url).call().map_err(|e| e.to_string())?.into_reader().take(MAX_BYTES).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    std::fs::write(&archive, &bytes).map_err(|e| e.to_string())?;
    // `tar` is part of Windows 10 and later, macOS and Linux, and reads both kinds of file
    let out = work.join("out");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut tar = std::process::Command::new("tar");
    tar.arg("-xf").arg(&archive).arg("-C").arg(&out);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        tar.creation_flags(0x0800_0000); // no console window
    }
    if !tar.status().map_err(|e| e.to_string())?.success() {
        return Err("the download could not be unpacked".into());
    }
    let new_exe = find_program(&out).ok_or("the program is not in the download")?;
    replace_program(&new_exe, exe)?;
    // macOS: the version shown by the system is in the bundle's Info.plist
    if let (Some(new_contents), Some(contents)) = (new_exe.parent().and_then(Path::parent), exe.parent().and_then(Path::parent)) {
        let (from, to) = (new_contents.join("Info.plist"), contents.join("Info.plist"));
        if from.is_file() && to.is_file() {
            let _ = std::fs::copy(from, to);
            // the icon of the bundle, named by the new Info.plist
            let icon = new_contents.join("Resources/HotWing.icns");
            if icon.is_file() && std::fs::create_dir_all(contents.join("Resources")).is_ok() {
                let _ = std::fs::copy(icon, contents.join("Resources/HotWing.icns"));
            }
        }
    }
    Ok(())
}

/// The program inside an unpacked release: at the top (Windows, Linux) or in the macOS bundle.
fn find_program(out: &Path) -> Option<PathBuf> {
    [out.join("hotwing.exe"), out.join("hotwing"), out.join("HotWing.app/Contents/MacOS/hotwing")].into_iter().find(|p| p.is_file())
}

/// Put `new` in the place of the running program `exe`.
fn replace_program(new: &Path, exe: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        // a rename gives the path a new file; the running program keeps the old one
        std::fs::rename(new, exe).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        let old = leftover(exe);
        let _ = std::fs::remove_file(&old);
        std::fs::rename(exe, &old).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(new, exe) {
            let _ = std::fs::rename(&old, exe); // put the running program back
            return Err(e.to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.10.0"), Some((1, 10, 0)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("v1.2.3-beta"), None);
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.0", "1.0.0"));
        assert!(!is_newer("nonsense", "1.0.0"));
    }

    #[test]
    fn the_release_file_follows_the_system() {
        assert_eq!(asset_name("windows", "x86_64"), Some("hotwing-windows-x64.zip"));
        assert_eq!(asset_name("macos", "aarch64"), Some("hotwing-macos-apple-silicon.zip"));
        assert_eq!(asset_name("linux", "aarch64"), Some("hotwing-linux-arm64.tar.gz"));
        assert_eq!(asset_name("freebsd", "x86_64"), None);
        // every name is one that the release workflow makes
        let workflow = include_str!("../.github/workflows/release.yml");
        for (os, arch) in [("windows", "x86_64"), ("windows", "aarch64"), ("macos", "aarch64"), ("macos", "x86_64"), ("linux", "x86_64"), ("linux", "aarch64")] {
            let name = asset_name(os, arch).unwrap();
            let stem = name.trim_end_matches(".zip").trim_end_matches(".tar.gz");
            assert!(workflow.contains(&format!("name: {stem},")), "{name} is not built by the release workflow");
        }
    }

    #[test]
    fn a_release_answer_gives_version_and_download() {
        let json = r#"{"tag_name":"v1.4.0","draft":false,"prerelease":false,"assets":[
            {"name":"hotwing-linux-x64.tar.gz","browser_download_url":"https://github.com/mihaelrodek/HotWing/releases/download/v1.4.0/hotwing-linux-x64.tar.gz"},
            {"name":"hotwing-windows-x64.zip","browser_download_url":"https://github.com/mihaelrodek/HotWing/releases/download/v1.4.0/hotwing-windows-x64.zip"}]}"#;
        let r = release_from_json(json, "windows", "x86_64").unwrap();
        assert_eq!(r.version, "1.4.0");
        assert!(r.url.ends_with("/v1.4.0/hotwing-windows-x64.zip"));
        // no file for the system, a pre-release, or a download from somewhere else: no update
        assert!(release_from_json(json, "macos", "aarch64").is_err());
        assert!(release_from_json(&json.replace("\"prerelease\":false", "\"prerelease\":true"), "windows", "x86_64").is_err());
        assert!(release_from_json(&json.replace("https://github.com/mihaelrodek/HotWing/", "https://example.com/"), "windows", "x86_64").is_err());
        assert!(release_from_json("not json", "windows", "x86_64").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_program_file_is_replaced() {
        let dir = std::env::temp_dir().join(format!("hotwing-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let (exe, new) = (dir.join("hotwing"), dir.join("out/hotwing"));
        std::fs::write(&exe, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        assert_eq!(find_program(&dir.join("out")), Some(new.clone()));
        replace_program(&new, &exe).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&exe).unwrap().permissions().mode() & 0o111, 0o111);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
