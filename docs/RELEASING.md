# Release Sidestep for Windows

Publish **two EXEs** from the same build. The app checks GitHub’s [latest stable release](https://api.github.com/repos/knife8435/sidestep/releases/latest) and verifies the portable EXE using its size and SHA-256 digest from GitHub. The repository holds the source, [guides](USAGE.md) and [optional adapter scripts](../adapters/README.md).

Setup always fetches the portable EXE for **its own version**. For 1.0.0 the exact URL is [`v1.0.0/Sidestep-Portable-win-x64.exe`](https://github.com/knife8435/sidestep/releases/download/v1.0.0/Sidestep-Portable-win-x64.exe). The packaging script embeds the expected size and SHA-256 in Setup. Keep each tag and EXE available unchanged so older installers still work. A modified or rebuilt portable EXE will fail verification with the original Setup.

## Build and check the downloads

Follow the [build guide](BUILDING.md) first. From the source root in PowerShell 7, run these commands on Windows x64.

```powershell
.\scripts\package.ps1 -Verify
.\scripts\verify.ps1 -Artifacts .\dist
```

The second command tests the portable EXE against a temporary local update server. Run a copy of the portable EXE in an empty writable folder. Change settings and restart to check that the profile persists in `data\`. After publication, use a clean Windows machine to check installation, shortcuts and uninstall. The installation folder should contain `Sidestep.exe` and `Sidestep.installed`. Check that settings persist in `%LOCALAPPDATA%\Sidestep-Rust`.

For a sign-in test, turn on **Run at startup**, sign out and back in, then check for one pet and a tray icon. The settings window should stay closed. Turn it off and confirm the shortcut disappears from `shell:startup`. For an installed copy, check that upgrading keeps the choice and uninstalling removes only its own shortcut.

To check a local pair of EXEs independently, run this from the source root. The verification modes never install the app. Exit code zero indicates success.

```powershell
$setup = '.\dist\Sidestep-Setup-win-x64.exe'
$check = Start-Process -FilePath $setup -WindowStyle Hidden -PassThru -Wait -ArgumentList '--verify-package .\dist\Sidestep-Portable-win-x64.exe'
if ($check.ExitCode -ne 0) { throw 'Setup rejected the local portable EXE' }
```

## Publish 1.0.0

1. Commit the tested source to [knife8435/sidestep](https://github.com/knife8435/sidestep). Keep `target/`, `dist/` and your local pet data out of the commit.
2. [Draft a release](https://github.com/knife8435/sidestep/releases/new) at that commit with tag **`v1.0.0`** and title **Sidestep 1.0.0**. Use the [changelog](https://github.com/knife8435/sidestep/blob/main/CHANGELOG.md) for notes.
3. Attach only these two files from `dist\`. The portable EXE has a 64 MiB limit. Setup embeds the MSI database. GitHub generates its own source archives.

   - `Sidestep-Portable-win-x64.exe`
   - `Sidestep-Setup-win-x64.exe`

4. Mark the release as latest, leave prerelease off and publish after both uploads finish.
5. Open the [release API response](https://api.github.com/repos/knife8435/sidestep/releases/latest) and check that `tag_name` is `v1.0.0`. In `dist\`, use the [PowerShell check](USAGE.md#first-launch) on each EXE to verify both published sizes and digests against the local build. In Sidestep 1.0.0 select **Tray → Updates → Check for updates**. Expect **Up to date**.

After publication, run this in the source root to test the download through Setup. A missing or private release fails this check.

```powershell
$setup = '.\dist\Sidestep-Setup-win-x64.exe'
$check = Start-Process -FilePath $setup -WindowStyle Hidden -PassThru -Wait -ArgumentList '--verify-download'
if ($check.ExitCode -ne 0) { throw 'Setup could not fetch and verify the published portable EXE' }
```

For link previews, upload [`assets/branding/social-preview.png`](https://github.com/knife8435/sidestep/blob/main/assets/branding/social-preview.png) in the repository’s [social preview settings](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/customizing-your-repositorys-social-media-preview).

## Rehearse an upgrade locally

From the source root, run `node .\updates\mock.cjs` to serve an inert test file. Use `node .\updates\mock.cjs --artifacts .\dist` to serve the real portable EXE instead. The mock advertises the next patch version, so a 1.0.0 build sees an offer for 1.0.1. This tests the app’s updater. Setup always uses the versioned GitHub URL and ignores `UpdateUrl`.

1. Quit Sidestep and copy the portable EXE into an empty test folder. Create a `data` folder beside it and save these settings in `data\preferences.json`.

   ```json
   {
     "UpdateUrl": "http://127.0.0.1:47322/manifest.json",
     "AutoUpdate": true,
     "LastUpdateCheckUtc": 0
   }
   ```

2. Start the test copy. Choose **Tray → Update to 1.0.1 → Download portable EXE**. Reopen the menu to confirm verification and use **Show downloaded EXE** to locate the file. **Never run a mock download.**
3. Stop the server with Ctrl+C. Use **Check for updates** to test offline handling. Startup alone may reuse the cached offer for 24 hours. Quit the test copy before returning to your usual folder.

For a custom feed, follow the [example manifest](../updates/manifest.example.json). Set `version` to a three-part version and provide the EXE’s direct `url`, `size` in bytes and hexadecimal `sha256` under `assets.rust`. Serve the manifest and EXE over HTTPS from the same origin without redirects. The manifest is limited to 64 KiB. Only local tests on `127.0.0.1` may use HTTP.

## Next release

Set the package version in `Cargo.toml` to a higher three-part number such as `1.0.1`. Run `cargo check` to refresh `Cargo.lock`, review the changes and update the changelog. Rebuild both EXEs and publish with the matching tag, such as `v1.0.1`. Verify the offer from an older installation. The app downloads the portable EXE only on request and never launches it. Test the upgrade of an installed copy with the new Setup.
