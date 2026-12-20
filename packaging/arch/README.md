# Arch / Omarchy package

`PKGBUILD` packages the official x86-64 or ARM64 release tarball as `sensei-bin`.
Both binaries come from the same release. Their SHA-256 sums are pinned from
that release's `checksums.txt`; there is no source compilation or checksum bypass.
The recipe currently targets the already-published v0.19.2 assets, not unreleased
working-tree changes.

From a checkout, as your normal user:

```sh
cd packaging/arch
makepkg -si
```

This installs `/usr/bin/sensei`, `/usr/bin/sensei-desktop`, the application
launcher and icon. Dependencies include `libpulse` (for `pactl` and `parec`),
`libx11`, `libxkbcommon`, `libglvnd`, and CA certificates. Recording still needs
a running PulseAudio or PipeWire-Pulse session. The desktop needs a tray host;
headless CLI use does not. Secret Service can come from an existing keyring
instead of the optional GNOME Keyring package.

No package is published to the AUR by this repository.

## Upgrade and remove

After this recipe is updated for a published release, run `makepkg -si` again.
`sensei update` never replaces the package-managed binaries. Stop recording and
save drafts before upgrading. Restart older servers and companions manually.
Remove the package with `sudo pacman -R sensei-bin`; keep the encrypted catalog,
recordings and catalog key.

Before switching from a user tarball install, stop Sensei and run
`sh scripts/install.sh --uninstall` from the repository root. Check `type -a
sensei sensei-desktop` for leftover manual or Cargo copies and stale user
launchers. For DEB/RPM migration, see the
[migration guide](../../README.md#linux-package-migration).

## Maintain the recipe

Only update the recipe after the release assets and `checksums.txt` exist:

1. Set `pkgver` to the published version, and reset `pkgrel` to `1`.
2. Copy the two `sensei_<version>_linux_{amd64,arm64}.tar.gz` SHA-256 values
   from that release's `checksums.txt` into the corresponding architecture arrays.
   Do not use `SKIP` or mix versions.
3. Run `bash scripts/test-arch-package.sh` from the repository root.
4. In this directory, run `makepkg --verifysource`, then `makepkg --cleanbuild`.
   Inspect `pacman -Qip ./*.pkg.tar.zst` and `pacman -Qlp ./*.pkg.tar.zst`.
   Build and smoke-test on each architecture before publishing the package.

The application version-bump script intentionally does not change this recipe:
unpublished versions have no downloadable assets or verified checksums yet.
