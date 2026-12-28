# Release Sidestep for Windows

Publish **two EXEs** from the same build. After the user confirms **Update and restart**, Sidestep rechecks GitHub’s [latest stable release](https://api.github.com/repos/knife8435/sidestep/releases/latest). It verifies the selected EXE’s size, x64 headers and GitHub SHA-256 digest before applying it. Both assets must have a digest. No separate checksum file is needed.

- **Portable** replaces the EXE under its original name, keeps `data\` and any `Sidestep.portable` marker, and restarts. The previous EXE stays in `data\updates\<version>\previous.bak` for recovery.
- **Installed** launches the verified Setup and exits. Setup waits for the app to close, fetches the portable EXE for **its own version**, checks the size and SHA-256 embedded during packaging, and runs the MSI. It verifies the installed bytes before restarting. Cancellation, errors or a pending reboot suppress restart.

## Build and check the downloads

Keep published tags and EXEs unchanged. This release uses Cargo version `1.1.0+1` and tag `v1.1.0.1`. For the next release, bump `Cargo.toml`, run `cargo check` to refresh `Cargo.lock`, then update the MCP version, example feed and [changelog](../CHANGELOG.md).

The build maps a positive numeric revision to the fourth field in the EXE, updater and Setup download URL. Use the dotted version for the GitHub tag and MCP. Sidestep compares all four numbers, treating a missing revision as zero. MSI compares only the first three fields, so the package uses a new ProductCode and an inclusive upgrade range. Test same-patch upgrades in a disposable VM. Older installers from the same patch can also match this range.

The default builds are unsigned. See [Code signing](SIGNING.md) to opt in to Authenticode during packaging. Signing changes the file bytes, so sign during the package build and keep the resulting pair together through publication.

Follow the [build guide](BUILDING.md) and run these commands in PowerShell 7 on Windows x64.

```powershell
.\scripts\package.ps1 -Verify
.\scripts\verify.ps1 -Artifacts .\dist
```

The second command tests the portable EXE against a temporary local update server. For manual checks, use a disposable Windows VM with a fresh profile. Copy the portable EXE to an empty writable folder and [point it at the mock feed](#rehearse-an-upgrade-locally).

- Play a fullscreen video or game. Check that the pet and any activity label disappear, then exit fullscreen and check that the pet returns. Repeat with **Hide pet** enabled and check that the pet stays hidden.
- In **Behavior**, bind both shortcuts. Try a combination already in use and check that the working binding survives. Restart Sidestep and test each shortcut from another app. Clear them and confirm the keys are released.
- Try **Win+Shift+S** and Print Screen, then complete and cancel a selection. Start an ordinary recording or share and check that a visible pet can appear. Check battery saver while unplugging and reconnecting power. Try one permitted Petdex link.
- Test **Harnesses → Activity → Bubbles** and a repeated prompt after the first bubble fades. In a disposable client profile, review one [preset](../adapters/README.md) at a time and check actual local events with the API enabled, then disable the listener and confirm normal client operation.

To check a local pair of EXEs independently, run this from the source root. The verification modes never install the app. Exit code zero indicates success.

```powershell
$setup = '.\dist\Sidestep-Setup-win-x64.exe'
$check = Start-Process -FilePath $setup -WindowStyle Hidden -PassThru -Wait -ArgumentList '--verify-package .\dist\Sidestep-Portable-win-x64.exe'
if ($check.ExitCode -ne 0) { throw 'Setup rejected the local portable EXE' }
```

## Publish a stable release

1. Commit the tested source to [knife8435/sidestep](https://github.com/knife8435/sidestep). Keep `target/`, `dist/` and your local pet data out of the commit.
2. [Draft a release](https://github.com/knife8435/sidestep/releases/new) at that commit with tag `v1.1.0.1` for **Sidestep 1.1.0.1**. Use the changelog for notes.
3. Attach only these two files from `dist\`. The updater accepts up to 64 MiB per EXE. Setup embeds the MSI database. GitHub generates its own source archives.

   - `Sidestep-Portable-win-x64.exe`
   - `Sidestep-Setup-win-x64.exe`

4. Mark the release as latest, leave prerelease off and publish after both uploads finish.
5. Check the new `tag_name` in the [release API response](https://api.github.com/repos/knife8435/sidestep/releases/latest). In `dist\`, use the [PowerShell check](USAGE.md#first-launch) with that tag on each EXE to compare the published sizes and digests with the local build. In the new version, select **System → Check for updates** and expect **Up to date**.

After publication, run this in the source root to test the download through Setup. A missing or private release fails this check.

```powershell
$setup = '.\dist\Sidestep-Setup-win-x64.exe'
$check = Start-Process -FilePath $setup -WindowStyle Hidden -PassThru -Wait -ArgumentList '--verify-download'
if ($check.ExitCode -ne 0) { throw 'Setup could not fetch and verify the published portable EXE' }
```

For link previews, upload [`assets/branding/social-preview.png`](https://github.com/knife8435/sidestep/blob/main/assets/branding/social-preview.png) in the repository’s [social preview settings](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/customizing-your-repositorys-social-media-preview).

## Rehearse an upgrade locally

**Custom feeds are download-only.** Use the [focused tests](BUILDING.md#run-the-checks) for simulated GitHub metadata, rejection of changed or corrupt downloads, portable restart and rollback. To try downloading from Settings, run `node .\updates\mock.cjs` for an inert test file or `node .\updates\mock.cjs --artifacts .\dist` for the packaged portable EXE. The mock advertises the next patch version. Setup always uses the versioned GitHub URL and ignores `UpdateUrl`.

1. Quit Sidestep and copy the portable EXE into an empty test folder. Create a `data` folder beside it and save these settings in `data\preferences.json`.

   ```json
   {
     "UpdateUrl": "http://127.0.0.1:47322/manifest.json",
     "AutoUpdate": true,
     "LastUpdateCheckUtc": 0
   }
   ```

2. Start the test copy. Open **System** and request the available update. Confirm the download and use **Show downloaded EXE** to locate the verified file. **Never run a mock download.**
3. Stop the server with Ctrl+C. Use **Check for updates** to test offline handling. Startup alone may reuse the cached offer for 24 hours. Quit the test copy before returning to your usual folder.

For a custom feed, follow the [example manifest](../updates/manifest.example.json). Set `version` to the numeric release version and provide the EXE’s direct `url`, `size` in bytes and hexadecimal `sha256` under `assets.rust`. Serve the manifest and EXE over HTTPS from the same origin without redirects. The manifest is limited to 64 KiB. Only local tests on `127.0.0.1` may use HTTP.

## Check a published upgrade

Use a fresh VM snapshot for each mode with the default GitHub feed. **Upgrade from 1.0.0 or 1.0.1 manually for this four-part tag.** Quit Sidestep and replace the portable EXE under the same name or run the new Setup for an installed copy.

To test an upgrade from 1.1.0 to 1.1.0.1, choose **Update and restart**, decline once, then confirm the offer. Check for one running copy with the original pets, settings and shortcuts. For Portable, check the backup and `data\` folder. For Setup, confirm only one Sidestep installation remains and check that the installed EXE reports `1.1.0.1` even though the MSI product version stays at `1.1.0`. Check `Sidestep.exe` and `Sidestep.installed` in the installation folder and the profile in `%LOCALAPPDATA%\Sidestep-Rust`.

Test **Run at startup** across sign-out and sign-in. Expect a pet and tray icon with settings closed. Turning it off should remove the shortcut from `shell:startup`. For an installed copy, confirm upgrade preserves the choice and uninstall removes only its own shortcut.
