use base::config::keys::OPTION_ALLOW_AUTO_UPDATE;
use hbb_common::{anyhow::anyhow, bail, config, log, ResultType};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const REPO: &str = "KevinKickass/rustdesk-host";
const TAG: &str = concat!("v", env!("CARGO_PKG_VERSION"), "-host.2");
const MAX_ARCHIVE: u64 = 128 * 1024 * 1024;
const MAX_BINARY: u64 = 256 * 1024 * 1024;
const LINUX: &str = "rustdesk-host-fedora43-x86_64.tar.gz";
const WINDOWS: &str = "rustdesk-host-windows-x86.zip";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

fn version(tag: &str) -> ResultType<[u32; 4]> {
    let bad_tag = || anyhow!("Invalid host release tag");
    let (base, revision) = tag
        .strip_prefix('v')
        .and_then(|v| v.split_once("-host."))
        .ok_or_else(bad_tag)?;
    let mut parts = base.split('.').chain([revision]);
    let mut numbers = [0; 4];
    for number in &mut numbers {
        let part = parts.next().ok_or_else(bad_tag)?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return Err(bad_tag());
        }
        *number = part.parse()?;
    }
    if parts.next().is_some() {
        return Err(bad_tag());
    }
    Ok(numbers)
}

impl Release {
    fn newer(&self, current: &str) -> ResultType<bool> {
        Ok(!self.draft && !self.prerelease && version(&self.tag_name)? > version(current)?)
    }

    fn asset(&self, name: &str) -> ResultType<&Asset> {
        let asset = self
            .assets
            .iter()
            .find(|a| a.name == name)
            .ok_or_else(|| anyhow!("Missing {name}"))?;
        if !(1..=MAX_ARCHIVE).contains(&asset.size) {
            bail!("Invalid host archive size");
        }
        Ok(asset)
    }
}

fn client() -> ResultType<Client> {
    Ok(Client::builder()
        .user_agent(format!("rustdesk-host/{TAG}"))
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 4
                && matches!(
                    attempt.url().host_str(),
                    Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()?)
}

fn latest(http: &Client) -> ResultType<Release> {
    let response = http
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .timeout(Duration::from_secs(20))
        .send()?
        .error_for_status()?;
    Ok(serde_json::from_reader(response.take(1024 * 1024))?)
}

fn download(http: &Client, release: &Release, asset: &Asset, dir: &Path) -> ResultType<File> {
    let url = format!(
        "https://github.com/{REPO}/releases/download/{}/{}",
        release.tag_name, asset.name
    );
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .ok_or_else(|| anyhow!("GitHub did not supply a SHA-256 digest"))?;
    let response = http.get(url).send()?.error_for_status()?;
    let mut archive = tempfile::tempfile_in(dir)?;
    if io::copy(&mut response.take(asset.size + 1), &mut archive)? != asset.size {
        bail!("Incomplete or oversized host archive");
    }
    crate::update_hash::verify_sha256_reader(&mut archive, sha256)
        .map_err(|e| anyhow!("Host archive verification failed: {e:?}"))?;
    Ok(archive)
}

// Only copy the two known regular files. Never unpack paths, links, service
// definitions or configuration from an archive into the installation.
fn write_binary(input: impl Read, path: &Path, package: &str) -> ResultType<()> {
    let mut file = File::options().create_new(true).write(true).open(path)?;
    let size = io::copy(&mut input.take(MAX_BINARY + 1), &mut file)?;
    if size == 0 || size > MAX_BINARY {
        bail!("Invalid host binary size");
    }
    file.sync_all()?;
    let mut binary = File::open(path)?;
    let mut header = [0; 64];
    binary.read_exact(&mut header)?;
    let valid = match package {
        LINUX => header.starts_with(b"\x7fELF\x02\x01") && header[18..20] == [0x3e, 0],
        WINDOWS if header.starts_with(b"MZ") => {
            let offset = u32::from_le_bytes(header[60..64].try_into()?);
            binary.seek(SeekFrom::Start(offset.into()))?;
            let mut pe = [0; 6];
            binary.read_exact(&mut pe)?;
            &pe == b"PE\0\0\x4c\x01"
        }
        _ => false,
    };
    if !valid {
        bail!("Wrong host binary format or architecture");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn unpack(archive: File, package: &str, dir: &Path) -> ResultType<&'static str> {
    let library = match package {
        LINUX => {
            let gz = flate2::read::GzDecoder::new(archive);
            let mut tar = tar::Archive::new(gz.take(2 * MAX_BINARY + 1024 * 1024));
            for entry in tar.entries()? {
                let entry = entry?;
                if !entry.header().entry_type().is_file() {
                    continue;
                }
                let name = match entry.path_bytes().as_ref() {
                    b"rustdesk-host" => "host",
                    b"libsciter-gtk.so" => "libsciter-gtk.so",
                    _ => continue,
                };
                write_binary(entry, &dir.join(name), package)?;
            }
            "libsciter-gtk.so"
        }
        WINDOWS => {
            let mut zip = zip::ZipArchive::new(archive)?;
            for (source, name) in [
                ("rustdesk-host-x86.exe", "host"),
                ("sciter.dll", "sciter.dll"),
            ] {
                let entry = zip.by_name(source)?;
                if !entry.is_file() {
                    bail!("Invalid host package");
                }
                write_binary(entry, &dir.join(name), package)?;
            }
            "sciter.dll"
        }
        _ => bail!("Unsupported host package"),
    };
    if !dir.join("host").is_file() || !dir.join(library).is_file() {
        bail!("Incomplete host package");
    }
    Ok(library)
}

fn replace(source: &Path, target: &Path) -> ResultType<()> {
    #[cfg(windows)]
    if target.try_exists()? {
        // A running image can be renamed, but cannot be overwritten in place.
        let mut previous = target.as_os_str().to_owned();
        previous.push(".previous");
        let previous = Path::new(&previous);
        if previous.try_exists()? {
            fs::remove_file(previous)?;
        }
        fs::rename(target, previous)?;
        if let Err(e) = fs::rename(source, target) {
            fs::rename(previous, target)?;
            return Err(e.into());
        }
        return Ok(());
    }
    fs::rename(source, target)?;
    Ok(())
}

fn install(dir: &Path, exe: &Path, library: &str) -> ResultType<()> {
    let lib = exe.with_file_name(library);
    let new_lib = dir.join(library);
    let backup = dir.join("old-library");
    let existing = lib.try_exists()?;
    let changed = !existing
        || crate::update_hash::sha256_reader_hex(&mut File::open(&lib)?)?
            != crate::update_hash::sha256_reader_hex(&mut File::open(&new_lib)?)?;
    if changed {
        if existing {
            fs::copy(&lib, &backup)?;
        }
        replace(&new_lib, &lib)?;
    }
    if let Err(err) = replace(&dir.join("host"), exe) {
        if changed {
            if existing {
                replace(&backup, &lib)?;
            } else {
                fs::remove_file(lib)?;
            }
        }
        return Err(err);
    }
    Ok(())
}

struct State {
    phase: &'static str,
    latest: String,
}

static STATE: Mutex<State> = Mutex::new(State {
    phase: "idle",
    latest: String::new(),
});
static RUNNING: OnceLock<(PathBuf, same_file::Handle)> = OnceLock::new();

fn enabled() -> bool {
    !config::is_disable_installation() && config::Config::get_bool_option(OPTION_ALLOW_AUTO_UPDATE)
}

fn check(install_tag: Option<String>, automatic: bool) -> ResultType<&'static str> {
    let (exe, running) = RUNNING
        .get()
        .ok_or_else(|| anyhow!("Host path unavailable"))?;
    if &same_file::Handle::from_path(exe)? != running {
        return Ok("restart");
    }
    let package = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => LINUX,
        ("windows", "x86") => WINDOWS,
        _ => return Ok("unsupported"),
    };
    let http = client()?;
    let release = latest(&http)?;
    let newer = release.newer(TAG)?;
    STATE.lock().unwrap().latest = release.tag_name.clone();
    if !newer {
        return Ok("current");
    }
    let asset = release.asset(package)?;
    let approved = if automatic {
        enabled()
    } else {
        install_tag.as_ref() == Some(&release.tag_name)
    };
    if !approved || config::is_disable_installation() {
        return Ok("available");
    }

    // The GUI and service can share a directory. Only the process that still
    // owns the installed image may commit an update, even after a long download.
    let parent = exe.parent().ok_or_else(|| anyhow!("Invalid host path"))?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(parent.join(".rustdesk-host-update.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)?;
    if &same_file::Handle::from_path(exe)? != running {
        return Ok("restart");
    }
    STATE.lock().unwrap().phase = "downloading";
    let dir = tempfile::tempdir_in(parent)?;
    let file = download(&http, &release, asset, dir.path())?;
    let library = unpack(file, package, dir.path())?;
    if automatic && !enabled() {
        return Ok("available");
    }
    if &same_file::Handle::from_path(exe)? == running {
        install(dir.path(), exe, library)?;
        log::info!("Installed {} for next host start", release.tag_name);
    }
    Ok("restart")
}

fn request(automatic: bool, install: bool) {
    let mut state = STATE.lock().unwrap();
    if matches!(state.phase, "checking" | "downloading" | "restart") {
        return;
    }
    let tag = (install && state.phase == "available").then(|| state.latest.clone());
    state.phase = "checking";
    state.latest.clear();
    std::thread::spawn(move || {
        let phase = match check(tag, automatic) {
            Ok(phase) => phase,
            Err(error) => {
                log::warn!("Host update failed: {error}");
                if error
                    .downcast_ref::<io::Error>()
                    .is_some_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
                {
                    "permission"
                } else {
                    "failed"
                }
            }
        };
        STATE.lock().unwrap().phase = phase;
    });
}

pub(crate) fn ui(action: &str) -> String {
    match action {
        "check" => request(false, false),
        "install" if !config::is_disable_installation() && !config::is_disable_settings() => {
            request(false, true)
        }
        _ => {}
    }
    let state = STATE.lock().unwrap();
    // A service may have installed the update on behalf of an unprivileged UI.
    let replaced = RUNNING.get().is_some_and(|(path, original)| {
        same_file::Handle::from_path(path).is_ok_and(|now| &now != original)
    });
    let phase = if replaced { "restart" } else { state.phase };
    serde_json::json!({
        "phase": phase, "latest": state.latest,
        "version": TAG, "repo": REPO,
    })
    .to_string()
}

pub(crate) fn start() {
    if config::is_disable_installation() {
        return;
    }
    let path = std::env::current_exe().and_then(|path| {
        let handle = same_file::Handle::from_path(&path)?;
        Ok((path, handle))
    });
    let image = match path {
        Ok(image) => image,
        Err(e) => {
            log::warn!("Cannot identify host executable: {e}");
            return;
        }
    };
    if RUNNING.set(image).is_err() {
        return;
    }
    std::thread::spawn(|| {
        let mut next = Instant::now();
        loop {
            if !enabled() {
                next = Instant::now();
            } else if Instant::now() >= next {
                request(true, false);
                next = Instant::now() + crate::updater::DUR_ONE_DAY;
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_stable_host_releases_qualify() -> ResultType<()> {
        let mut r = Release {
            tag_name: "v1.5.5-host.10".into(),
            draft: false,
            prerelease: false,
            assets: vec![],
        };
        assert!(r.newer("v1.5.5-host.9")?);
        assert!(!r.newer("v1.5.5-host.10")?);
        assert!(!r.newer("v1.5.6-host.1")?);
        r.draft = true;
        assert!(!r.newer("v1.5.5-host.1")?);
        r.draft = false;
        r.prerelease = true;
        assert!(!r.newer("v1.5.5-host.1")?);
        for invalid in [
            "v2.0.0",
            "nightly",
            "v2.0.0-host.2-rc",
            "v2.0.0-host.1/other",
        ] {
            assert!(version(invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn failed_replacement_preserves_runtime_and_branding() -> ResultType<()> {
        let app = tempfile::tempdir()?;
        let dir = tempfile::tempdir_in(app.path())?;
        let exe = app.path().join("host.exe");
        let lib = app.path().join("sciter.dll");
        let logo = app.path().join("logo.png");
        fs::write(&exe, b"old host")?;
        fs::write(&lib, b"old runtime")?;
        fs::write(&logo, b"custom")?;
        fs::write(dir.path().join("sciter.dll"), b"new runtime")?;
        assert!(install(dir.path(), &exe, "sciter.dll").is_err());
        assert_eq!(fs::read(&exe)?, b"old host");
        assert_eq!(fs::read(&lib)?, b"old runtime");
        assert_eq!(fs::read(logo)?, b"custom");
        Ok(())
    }

    #[test]
    #[ignore = "downloads real GitHub release assets into an isolated test directory"]
    fn verify_published_host_bundles() -> ResultType<()> {
        let http = client()?;
        let release = latest(&http)?;
        version(&release.tag_name)?;
        for package in [LINUX, WINDOWS] {
            let app = tempfile::tempdir()?;
            let dir = tempfile::tempdir_in(app.path())?;
            let asset = release.asset(package)?;
            let archive = download(&http, &release, asset, dir.path())?;
            let library = unpack(archive, package, dir.path())?;
            let exe = app.path().join("host");
            fs::write(&exe, b"previous host")?;
            fs::write(app.path().join("logo.png"), b"custom")?;
            install(dir.path(), &exe, library)?;
            assert!(exe.metadata()?.len() > 1024);
            assert!(app.path().join(library).is_file());
            assert_eq!(fs::read(app.path().join("logo.png"))?, b"custom");
            assert!(!app.path().join("rustdesk-host.service").exists());
            println!("Verified {} {package}", release.tag_name);
        }
        Ok(())
    }
}
