//! The app's own updates. This build never checks a release server, never
//! downloads anything, and never installs a new version of itself: no
//! phone-home, no update machinery. App updates come from your own
//! packaging, the same way the first install did. What remains here is the
//! core's state for the settings screen, the user-invoked core update
//! (`hc update`, started by the person through `app.update_core`, keeping
//! terminals running), and the app-restart helper the setup screens use.

use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;
use std::process::Stdio;
use std::sync::Mutex;

/// Where this app is installed: the folder (Linux) or bundle (macOS) that
/// `relaunch` reopens. Read once.
fn root() -> Option<PathBuf> {
    static ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    ROOT.get_or_init(find_root).clone()
}

fn find_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let dir = exe.parent()?;
    if cfg!(target_os = "macos") {
        // Herdr.app/Contents/MacOS/Herdr
        let bundle = dir.parent()?.parent()?;
        (bundle.extension()? == "app").then(|| bundle.to_path_buf())
    } else {
        // The release folder holds the binary and its icon; cargo's target/ doesn't.
        dir.join("herdr-app.svg").is_file().then(|| dir.to_path_buf())
    }
}

/// The core the app runs, from its `server.status`, and a newer release waiting.
#[derive(Clone, Default, serde::Serialize)]
pub struct CoreInfo {
    pub version: Option<String>,
    /// A package manager that owns it (homebrew, nix, mise): never updated by the app.
    pub managed: Option<String>,
    pub ready: Option<String>,
    pub updating: bool,
    pub error: Option<String>,
}

static CORE: Mutex<CoreInfo> = Mutex::new(CoreInfo { version: None, managed: None, ready: None, updating: false, error: None });

pub fn core() -> CoreInfo {
    CORE.lock().unwrap().clone()
}

/// What the connected core says about itself (on connect and every reconnect).
pub fn set_core(version: Option<String>, managed: Option<String>) {
    let mut c = CORE.lock().unwrap();
    if let (Some(have), Some(ready)) = (&version, &c.ready)
        && !newer(ready, have)
    {
        c.ready = None;
    }
    c.version = version;
    c.managed = managed;
    if c.managed.is_some() {
        c.error = None;
    }
}

/// For the settings screen: both programs. `checked`/`checks`/`checking` and
/// the app's `ready`/`updates` are constant in this build, kept for shape
/// compatibility with mods that read `updates()`.
pub fn status() -> serde_json::Value {
    serde_json::json!({
        "app": { "version": env!("CARGO_PKG_VERSION"), "ready": Option::<String>::None, "updates": false },
        "notes": crate::update_notes::notes(None),
        "core": core(),
        "checked": Option::<u64>::None,
        "checks": false,
        "checking": false,
    })
}

/// `hc update` (terminals keep running; the app reconnects when the core restarts).
pub fn update_core() {
    {
        let mut c = CORE.lock().unwrap();
        if c.updating || c.managed.is_some() {
            return;
        }
        c.updating = true;
        c.error = None;
    }
    std::thread::spawn(|| {
        let result = crate::core_bin::update();
        let mut c = CORE.lock().unwrap();
        c.updating = false;
        match result {
            Ok(now) => {
                c.version = Some(now.trim_start_matches("hc ").to_owned());
                c.ready = None;
            }
            Err(e) => {
                c.error = Some(e);
            }
        }
    });
}

/// A hex digest; the update-notes media cache names its files this way.
pub(crate) fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn exe_in(app: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        app.join("Contents/MacOS/Herdr")
    } else {
        app.join(format!("herdr-app{}", std::env::consts::EXE_SUFFIX))
    }
}

/// `a` is a later version than `b` (semver; `0.2.0-rc.1` comes before `0.2.0`).
pub(crate) fn newer(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> (Vec<u64>, Option<&str>) {
        let (core, pre) = v.trim_start_matches('v').split_once('-').map_or((v.trim_start_matches('v'), None), |(c, p)| (c, Some(p)));
        (core.split('.').map(|n| n.parse().unwrap_or(0)).collect(), pre)
    }
    let ((ca, pa), (cb, pb)) = (parts(a), parts(b));
    match ca.cmp(&cb) {
        std::cmp::Ordering::Equal => match (pa, pb) {
            (None, Some(_)) => true,
            (Some(x), Some(y)) => x > y,
            _ => false,
        },
        o => o == std::cmp::Ordering::Greater,
    }
}

/// Opens the app again once this process has exited (the setup screens and `app.restart`).
#[cfg(windows)]
pub fn relaunch() -> bool {
    let Some(exe) = relaunch_exe(root()) else { return false };
    let exe = exe.to_string_lossy().replace('\'', "''");
    let script = format!("Wait-Process -Id {} -ErrorAction SilentlyContinue; Start-Process '{exe}'", std::process::id());
    let mut command = crate::spawn::command("powershell");
    let spawned = command
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!("cannot reopen the app: {e}");
            false
        }
    }
}

/// Opens the app again once this process has exited (the setup screens and `app.restart`).
#[cfg(unix)]
pub fn relaunch() -> bool {
    let root = root();
    let bundle = cfg!(target_os = "macos") && root.is_some();
    let target = if bundle { root } else { relaunch_exe(root) };
    let Some(target) = target else { return false };
    let open = if bundle { r#"open "$1""# } else { r#"exec "$1""# };
    let script = format!("while kill -0 \"$0\" 2>/dev/null; do sleep 0.1; done; {open}");
    let spawned = {
        use std::os::unix::process::CommandExt;
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(script)
            .arg(std::process::id().to_string())
            .arg(target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
    };
    match spawned {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!("cannot reopen the app: {e}");
            false
        }
    }
}

fn relaunch_exe(root: Option<PathBuf>) -> Option<PathBuf> {
    root.map(|root| exe_in(&root)).or_else(|| std::env::current_exe().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_build_reopens_itself_an_installation_reopens_in_place() {
        assert_eq!(relaunch_exe(None), std::env::current_exe().ok());
        let root = PathBuf::from("install");
        assert_eq!(relaunch_exe(Some(root.clone())), Some(exe_in(&root)));
    }

    #[test]
    fn managed_cores_are_left_to_their_package_manager() {
        for manager in ["nix", "homebrew", "mise", "system package manager"] {
            CORE.lock().unwrap().error = Some("an earlier update failed".into());
            set_core(Some("0.1.18".into()), Some(manager.into()));
            update_core();
            let state = core();
            assert_eq!(state.managed.as_deref(), Some(manager));
            assert!(!state.updating);
            assert!(state.error.is_none(), "a stale error must not persist for a managed core");
        }
        set_core(Some("0.1.18".into()), None);
        assert!(core().managed.is_none());
    }

    #[test]
    fn versions_compare_like_semver() {
        assert!(newer("0.2.0", "0.1.9"));
        assert!(newer("0.10.0", "0.9.0"));
        assert!(newer("1.0.0", "1.0.0-rc.1"));
        assert!(!newer("1.0.0-rc.1", "1.0.0"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn sha256_is_hex() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}