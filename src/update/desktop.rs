//! Install a complete signed bundle without modifying the standalone CLI.
use super::{Release, download, stable_version};
use anyhow::{Context, Result, ensure};
use fs4::FileExt;
use std::{
    ffi::CString,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
};

fn user_app() -> Result<PathBuf> {
    Ok(dirs::home_dir()
        .context("Missing home directory")?
        .join("Applications/Sensei.app"))
}

pub(super) fn update_bundle(agent: &ureq::Agent, release: &Release, exe: &Path) -> Result<()> {
    ensure!(
        user_app()?
            .join("Contents/MacOS/sensei")
            .canonicalize()
            .is_ok_and(|p| p == exe),
        "Update this copy of Sensei.app through its installer. The CLI inside a signed app cannot be replaced separately."
    );
    install(agent, release)
}

fn verify(app: &Path) -> Result<semver::Version> {
    ensure!(
        !app.is_symlink()
            && app.join("Contents/MacOS/sensei-desktop").is_file()
            && app.join("Contents/MacOS/sensei").is_file(),
        "Expected a complete Sensei.app at {}",
        app.display()
    );
    ensure!(
        Command::new("/usr/bin/codesign")
            .args([
                "--verify",
                "--strict",
                "--deep",
                "-R=anchor apple generic and identifier \"com.iwonderdesigns.sensei.desktop\""
            ])
            .arg(app)
            .status()?
            .success(),
        "Sensei.app signature or identifier did not verify"
    );
    ensure!(
        Command::new("/usr/sbin/spctl")
            .args(["--assess", "--type", "execute"])
            .arg(app)
            .status()?
            .success(),
        "macOS did not accept the signed Sensei.app"
    );
    let plist = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()?;
    ensure!(plist.status.success(), "Missing Sensei.app version");
    semver::Version::parse(std::str::from_utf8(&plist.stdout)?.trim())
        .context("Invalid Sensei.app version")
}

// Install on the same filesystem. On upgrade the old app moves into the
// temporary directory in the same operation that makes the new one visible.
fn publish(source: &Path, destination: &Path, replace: bool) -> Result<()> {
    let from = CString::new(source.as_os_str().as_bytes())?;
    let to = CString::new(destination.as_os_str().as_bytes())?;
    let flags = if replace {
        libc::RENAME_SWAP
    } else {
        libc::RENAME_EXCL
    };
    // SAFETY: Both C strings are NUL-terminated and live through the call.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), flags) } != 0 {
        return Err(std::io::Error::last_os_error()).context("Could not install Sensei.app");
    }
    Ok(())
}

fn archive_name(release: &Release, version: &semver::Version) -> String {
    let arm = format!("Sensei_{version}_darwin_arm64.zip");
    let legacy = format!("Sensei_{version}_universal.zip");
    if release.assets.iter().any(|a| a.name == arm)
        || !release.assets.iter().any(|a| a.name == legacy)
    {
        arm
    } else {
        legacy
    }
}

pub(super) fn install(agent: &ureq::Agent, release: &Release) -> Result<()> {
    ensure!(
        cfg!(target_arch = "aarch64"),
        "Sensei.app requires Apple Silicon"
    );
    let version = stable_version(&release.tag_name).context("Invalid release version")?;
    let app = user_app()?;
    let parent = app.parent().unwrap();
    fs::create_dir_all(parent)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(parent.join(".sensei-install.lock"))?;
    FileExt::try_lock(&lock).context("Another installation is in progress")?;
    let replace = app.try_exists()?;
    if replace {
        let installed = verify(&app).context("Refusing to replace an unrecognized application")?;
        if installed >= version {
            println!(
                "Sensei.app {installed} is already installed. Run sensei companion to launch it."
            );
            return Ok(());
        }
    } else {
        ensure!(
            !Path::new("/Applications/Sensei.app").exists(),
            "Sensei.app is already installed in /Applications. Run sensei companion to launch it."
        );
    }
    let name = archive_name(release, &version);
    let bytes = download(agent, release, &name)?;
    let tmp = tempfile::tempdir_in(parent)?;
    let archive = tmp.path().join("download.zip");
    fs::write(&archive, bytes)?;
    let unpack = tmp.path().join("unpack");
    ensure!(
        Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(archive)
            .arg(&unpack)
            .status()?
            .success(),
        "Could not unpack the companion"
    );
    let staged = unpack.join("Sensei.app");
    ensure!(verify(&staged)? == version, "Unexpected Sensei.app version");
    let output = Command::new(staged.join("Contents/MacOS/sensei"))
        .arg("--version")
        .output()?;
    ensure!(
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).trim()
                == format!("sensei {}", release.tag_name),
        "Unexpected bundled CLI version"
    );
    publish(&staged, &app, replace)?;
    println!(
        "Installed Sensei {} at {}. Run sensei companion to launch it.",
        release.tag_name,
        app.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_cli_is_never_a_standalone_update_target() {
        let exe = Path::new("/example/Sensei.app/Contents/MacOS/sensei");
        assert_eq!(
            super::super::detect_installation(exe).unwrap(),
            super::super::Installation::Bundle
        );
    }

    #[test]
    fn refuse_an_unrelated_app() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("untouched"), "fixture").unwrap();
        assert!(verify(dir.path()).is_err());
        assert!(dir.path().join("untouched").exists());
    }

    #[test]
    fn prefer_arm64_but_accept_older_universal_releases() {
        let version = semver::Version::new(0, 12, 0);
        let mut release = Release {
            tag_name: "v0.12.0".into(),
            html_url: String::new(),
            assets: vec![],
        };
        for suffix in ["universal", "darwin_arm64"] {
            let name = format!("Sensei_{version}_{suffix}.zip");
            release.assets.push(crate::update::Asset {
                name: name.clone(),
                digest: None,
            });
            assert_eq!(archive_name(&release, &version), name);
        }
    }

    #[test]
    fn install_is_exclusive_and_upgrade_swaps_complete_directories() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Sensei.app");
        let staged = dir.path().join("new");
        fs::create_dir(&staged).unwrap();
        fs::write(staged.join("old"), "").unwrap();
        publish(&staged, &app, false).unwrap();
        fs::create_dir(&staged).unwrap();
        fs::write(staged.join("new"), "").unwrap();
        assert!(publish(&staged, &app, false).is_err());
        assert!(app.join("old").is_file());
        publish(&staged, &app, true).unwrap();
        assert!(app.join("new").is_file());
        assert!(staged.join("old").is_file());
    }
}
