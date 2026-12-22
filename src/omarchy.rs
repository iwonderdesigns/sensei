//! Install the bundled Omarchy bar widget into the current user's shell.
//!
//! The plugin files are embedded so a Sensei upgrade can update the widget
//! without downloading a second artifact. Installation replaces the whole
//! plugin directory, which also removes files left by older versions.
use crate::cli::OmarchyCommand;
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const PLUGIN_ID: &str = "iwonderdesigns.sensei";

const FILES: &[(&str, &str)] = &[
    (
        "BarWidget.qml",
        include_str!("../packaging/omarchy/plugins/iwonderdesigns.sensei/BarWidget.qml"),
    ),
    (
        "SenseiPanel.qml",
        include_str!("../packaging/omarchy/plugins/iwonderdesigns.sensei/SenseiPanel.qml"),
    ),
    (
        "SenseiIcon.qml",
        include_str!("../packaging/omarchy/plugins/iwonderdesigns.sensei/SenseiIcon.qml"),
    ),
    (
        "PlainText.qml",
        include_str!("../packaging/omarchy/plugins/iwonderdesigns.sensei/PlainText.qml"),
    ),
    (
        "RecentRow.qml",
        include_str!("../packaging/omarchy/plugins/iwonderdesigns.sensei/RecentRow.qml"),
    ),
    (
        "manifest.json",
        include_str!("../packaging/omarchy/plugins/iwonderdesigns.sensei/manifest.json"),
    ),
    (
        "i18n/en.json",
        include_str!("../packaging/omarchy/plugins/iwonderdesigns.sensei/i18n/en.json"),
    ),
];

#[derive(Debug, PartialEq, Eq)]
pub struct InstallOutcome {
    pub first_install: bool,
    pub changed: bool,
    pub skipped_git: bool,
}

/// Whether this machine has Omarchy's shell and plugin directory.
pub fn detected() -> bool {
    if let Some(value) = std::env::var_os("SENSEI_OMARCHY") {
        return matches!(
            value.to_string_lossy().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        );
    }
    cfg!(target_os = "linux") && Path::new("/usr/share/omarchy").is_dir()
}

/// Whether a plugin directory already exists for the current user.
pub fn installed() -> bool {
    plugin_dir().is_ok_and(|path| path.is_dir())
}

fn plugin_dir() -> Result<PathBuf> {
    // Omarchy's PluginRegistry reads $HOME/.config/omarchy/plugins directly,
    // regardless of XDG_CONFIG_HOME.
    Ok(dirs::home_dir()
        .context("Cannot locate the home directory")?
        .join(".config/omarchy/plugins")
        .join(PLUGIN_ID))
}

pub fn run(command: OmarchyCommand) -> Result<()> {
    match command {
        OmarchyCommand::InstallPlugin { auto, enable } => {
            if auto && !detected() {
                return Ok(());
            }
            if !cfg!(target_os = "linux") {
                anyhow::bail!("The Omarchy widget is only available on Linux");
            }

            let outcome = install()?;
            if outcome.skipped_git {
                println!(
                    "{PLUGIN_ID} is managed by git; leaving it unchanged. Update it with `omarchy plugin update {PLUGIN_ID}`."
                );
            } else if outcome.changed {
                println!(
                    "{} {PLUGIN_ID}",
                    if outcome.first_install {
                        "Installed"
                    } else {
                        "Updated"
                    }
                );
            } else {
                println!("{PLUGIN_ID} is already up to date");
            }
            if enable
                && outcome.first_install
                && !outcome.skipped_git
                && let Err(error) = enable_bar()
            {
                eprintln!("warning: {error:#}");
                eprintln!("Add it later with: omarchy bar put {PLUGIN_ID} --section right");
            }
            Ok(())
        }
    }
}

fn enable_bar() -> Result<()> {
    let status = Command::new("omarchy")
        .args(["bar", "put", PLUGIN_ID, "--section", "right"])
        .status()
        .context("Cannot run `omarchy bar put`")?;
    ensure!(status.success(), "`omarchy bar put` did not succeed");
    Ok(())
}

fn notify_shell() {
    for args in [
        ["shell", "rescanPlugins"].as_slice(),
        ["shell", "reloadPlugins"].as_slice(),
    ] {
        let _ = Command::new("omarchy-shell")
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

fn install() -> Result<InstallOutcome> {
    let outcome = install_at(&plugin_dir()?)?;
    if outcome.changed {
        notify_shell();
    }
    Ok(outcome)
}

fn install_at(target: &Path) -> Result<InstallOutcome> {
    let parent = target
        .parent()
        .context("The Omarchy plugin directory has no parent")?;
    fs::create_dir_all(parent).with_context(|| format!("Cannot create {}", parent.display()))?;

    let existed = target.try_exists()?;
    if existed {
        let metadata = target.symlink_metadata()?;
        ensure!(
            metadata.is_dir() && !metadata.file_type().is_symlink(),
            "{} exists and is not a regular directory",
            target.display()
        );
        if target.join(".git").is_dir() {
            return Ok(InstallOutcome {
                first_install: false,
                changed: false,
                skipped_git: true,
            });
        }
    }

    let stage = tempfile::Builder::new()
        .prefix(".sensei-plugin-new-")
        .tempdir_in(parent)
        .with_context(|| format!("Cannot stage the widget in {}", parent.display()))?;
    for (name, contents) in FILES {
        let path = stage.path().join(name);
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        fs::write(&path, contents)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(stage.path(), fs::Permissions::from_mode(0o755))?;
    }

    if existed && same_tree(stage.path(), target)? {
        return Ok(InstallOutcome {
            first_install: false,
            changed: false,
            skipped_git: false,
        });
    }

    let first_install = !existed;
    let stage = stage.keep();
    if existed {
        let backup = tempfile::Builder::new()
            .prefix(".sensei-plugin-old-")
            .tempdir_in(parent)?
            .keep();
        fs::remove_dir(&backup)?;
        fs::rename(target, &backup).with_context(|| {
            format!(
                "Cannot move the existing widget aside from {}",
                target.display()
            )
        })?;
        if let Err(error) = fs::rename(&stage, target) {
            let _ = fs::rename(&backup, target);
            let _ = fs::remove_dir_all(&stage);
            return Err(error).context("Cannot put the new widget in place");
        }
        fs::remove_dir_all(&backup)?;
    } else if let Err(error) = fs::rename(&stage, target) {
        let _ = fs::remove_dir_all(&stage);
        return Err(error).context("Cannot put the new widget in place");
    }

    Ok(InstallOutcome {
        first_install,
        changed: true,
        skipped_git: false,
    })
}

fn same_tree(left: &Path, right: &Path) -> Result<bool> {
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Kind {
        Directory,
        File,
        Other,
    }
    let entries = |directory: &Path| -> Result<BTreeSet<(String, Kind)>> {
        let mut entries = BTreeSet::new();
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let kind = if kind.is_dir() {
                Kind::Directory
            } else if kind.is_file() {
                Kind::File
            } else {
                Kind::Other
            };
            entries.insert((entry.file_name().to_string_lossy().into_owned(), kind));
        }
        Ok(entries)
    };
    if entries(left)? != entries(right)? {
        return Ok(false);
    }
    for (name, kind) in entries(left)? {
        let left = left.join(&name);
        let right = right.join(&name);
        match kind {
            Kind::Directory => {
                if !same_tree(&left, &right)? {
                    return Ok(false);
                }
            }
            Kind::File => {
                if fs::read(left)? != fs::read(right)? {
                    return Ok(false);
                }
            }
            Kind::Other => return Ok(false),
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_updates_and_removes_stale_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join(PLUGIN_ID);
        let first = install_at(&target)?;
        assert!(first.first_install);
        assert!(first.changed);
        for (name, _) in FILES {
            assert!(target.join(name).is_file(), "{name}");
        }

        let again = install_at(&target)?;
        assert_eq!(
            again,
            InstallOutcome {
                first_install: false,
                changed: false,
                skipped_git: false,
            }
        );

        fs::write(target.join("BarWidget.qml"), "old")?;
        fs::write(target.join("stale.qml"), "stale")?;
        let updated = install_at(&target)?;
        assert!(updated.changed);
        assert!(!updated.first_install);
        assert!(!target.join("stale.qml").exists());
        assert_ne!(fs::read_to_string(target.join("BarWidget.qml"))?, "old");
        Ok(())
    }

    #[test]
    fn leaves_git_managed_plugins_alone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join(PLUGIN_ID);
        fs::create_dir_all(target.join(".git"))?;
        let outcome = install_at(&target)?;
        assert!(outcome.skipped_git);
        assert!(!target.join("manifest.json").exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_symlinked_plugin_directory() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let real = dir.path().join("real");
        fs::create_dir(&real)?;
        let target = dir.path().join(PLUGIN_ID);
        std::os::unix::fs::symlink(&real, &target)?;
        assert!(install_at(&target).is_err());
        assert!(fs::read_dir(real)?.next().is_none());
        Ok(())
    }
}
