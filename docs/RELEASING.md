# Release Sidestep for Windows

The app checks GitHub’s [latest stable release](https://api.github.com/repos/knife8435/sidestep/releases/latest) and uses the SHA-256 digest that GitHub provides for the portable ZIP. No separate update manifest is required.

Setup always fetches the ZIP for **its own version**. For 1.0.0 the exact URL is [`v1.0.0/Sidestep-Portable-win-x64.zip`](https://github.com/knife8435/sidestep/releases/download/v1.0.0/Sidestep-Portable-win-x64.zip). Setup embeds the expected size and SHA-256 at build time. Keep the tag and asset available so older Setup downloads still work. Replacing or repacking the ZIP breaks those installers.

## Build and check the downloads

Follow the [build guide](BUILDING.md) first. From the source root in PowerShell 7, run these commands on Windows x64.

```powershell
.\scripts\package.ps1 -Verify
.\scripts\verify.ps1 -Artifacts .\dist
```

The second command tests the ZIP against a temporary local update server. Try both portable builds in separate writable folders, quitting between runs. Change settings and restart each copy. Use a clean test machine to check installation, shortcuts and uninstall after the files are available on GitHub.

For a sign-in test, turn on **Run at startup**, sign out and back in, then check for one pet and a tray icon. The settings window should stay closed. Turn it off and confirm the shortcut disappears from `shell:startup`. For an installed copy, check that upgrading keeps the choice and uninstalling removes only its own shortcut.

To check a local Setup and ZIP pair independently, run this from the source root. The verification modes never install the app. Exit code zero indicates success.

```powershell
$setup = '.\dist\Sidestep-Setup-win-x64.exe'
$check = Start-Process -FilePath $setup -WindowStyle Hidden -PassThru -Wait -ArgumentList '--verify-package .\dist\Sidestep-Portable-win-x64.zip'
if ($check.ExitCode -ne 0) { throw 'Setup rejected the local ZIP' }
```

## Publish 1.0.0

1. Commit the tested source to [knife8435/sidestep](https://github.com/knife8435/sidestep). Keep `target/`, `dist/` and your local pet data out of the commit.
2. [Draft a release](https://github.com/knife8435/sidestep/releases/new) at that commit with tag **`v1.0.0`** and title **Sidestep 1.0.0**. Use the [changelog](https://github.com/knife8435/sidestep/blob/main/CHANGELOG.md) for notes.
3. Attach these four files unchanged from the same `dist\` build. Keep the ZIP under 64 MiB. The MSI database is embedded in Setup. GitHub’s automatic source archives cannot supply the application files.

   - `Sidestep-Portable-win-x64.exe`
   - `Sidestep-Setup-win-x64.exe`
   - `Sidestep-Portable-win-x64.zip`
   - `SHA256SUMS.txt`

4. Mark the release as latest, leave prerelease off and publish after all four uploads finish.
5. Open the [release API response](https://api.github.com/repos/knife8435/sidestep/releases/latest). Check `tag_name` and find the ZIP in `assets`. Its `state` should be `uploaded` and its `digest` should be `sha256:` followed by the ZIP’s hash in `SHA256SUMS.txt`. In Sidestep 1.0.0 select **Tray → Updates → Check for updates**. Expect **Up to date**.

After publication, run this in the source root to test the download through Setup. A missing or private release fails this check.

```powershell
$setup = '.\dist\Sidestep-Setup-win-x64.exe'
$check = Start-Process -FilePath $setup -WindowStyle Hidden -PassThru -Wait -ArgumentList '--verify-download'
if ($check.ExitCode -ne 0) { throw 'Setup could not fetch and verify the published ZIP' }
```

For link previews, upload [`assets/branding/social-preview.png`](https://github.com/knife8435/sidestep/blob/main/assets/branding/social-preview.png) in the repository’s [social preview settings](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/customizing-your-repositorys-social-media-preview).

## Rehearse an upgrade locally

From the source root, run `node .\updates\mock.cjs`. The mock advertises the next patch version and serves a ZIP containing only a text file. For a 1.0.0 build it offers 1.0.1. This tests the app’s updater. Setup always uses the pinned GitHub URL and ignores `UpdateUrl`.

1. Quit Sidestep and extract the portable ZIP into an empty test folder. Create `data\preferences.json` there with the following settings.

   ```json
   {
     "UpdateUrl": "http://127.0.0.1:47322/manifest.json",
     "AutoUpdate": true,
     "LastUpdateCheckUtc": 0
   }
   ```

2. Start the test copy. Choose **Tray → Update to 1.0.1 → Download portable ZIP**. Reopen the menu to confirm verification. **Never install the mock download.**
3. Stop the server with Ctrl+C. Use **Check for updates** to test offline handling. Startup alone may reuse the cached offer for 24 hours. Quit the test copy before returning to your usual folder.

For a custom feed, follow the [example manifest](https://github.com/knife8435/sidestep/blob/main/updates/manifest.example.json). Use a direct HTTPS URL and serve the ZIP from the same origin. The manifest is limited to 64 KiB. Only local tests on `127.0.0.1` may use HTTP. Custom feeds cannot redirect.

## Next release

Set the package version in `Cargo.toml` to a higher three-part number such as `1.0.1`. Run `cargo check` to refresh `Cargo.lock`, review the changes and update the changelog. Rebuild all four files and publish with the matching tag, such as `v1.0.1`. Verify the offer from an older installation. The app downloads the portable ZIP only on request. Test the upgrade of an installed copy with the new Setup.
