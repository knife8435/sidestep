# Release Sidestep for Windows

Sidestep reads the [latest stable release](https://api.github.com/repos/knife8435/sidestep/releases/latest) from GitHub. The tag carries the version. Keep the ZIP filename the same across releases. GitHub supplies its SHA-256 digest, so you can publish without a separate update manifest.

## Build and check the download

Follow the [build guide](BUILDING.md) first. From the source root in PowerShell 7, run these commands on Windows x64.

```powershell
.\scripts\package.ps1 -Verify
.\scripts\verify.ps1 -Artifacts .\dist
```

The second command tests the actual ZIP against a temporary local update server. Extract the ZIP into a fresh folder and try launching, changing settings and restarting before publishing.

## Publish 1.0.0

1. Commit the tested source to [knife8435/sidestep](https://github.com/knife8435/sidestep). Keep `target/`, `dist/` and your local pet data out of the commit.
2. [Draft a release](https://github.com/knife8435/sidestep/releases/new) at that commit with tag **`v1.0.0`** and title **Sidestep 1.0.0**. Use the [changelog](https://github.com/knife8435/sidestep/blob/main/CHANGELOG.md) for notes.
3. Attach **`dist\Sidestep-Portable-win-x64.zip`** and **`dist\SHA256SUMS.txt`**. Keep the ZIP under 64 MiB. Mark the release as latest, leave prerelease off and publish only after both uploads finish.
4. Open the [release API response](https://api.github.com/repos/knife8435/sidestep/releases/latest). Check `tag_name` and find the ZIP in `assets`. Its `state` should be `uploaded` and its `digest` should be `sha256:` followed by the hash in `SHA256SUMS.txt`. In Sidestep 1.0.0 select **Tray → Updates → Check for updates**. Expect **Up to date**.

For link previews, upload [`assets/branding/social-preview.png`](https://github.com/knife8435/sidestep/blob/main/assets/branding/social-preview.png) in the repository’s [social preview settings](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/customizing-your-repositorys-social-media-preview).

## Rehearse an upgrade locally

From the source root, run `node .\updates\mock.cjs`. The mock advertises the next patch version and serves a ZIP containing only a text file. For a 1.0.0 build it offers 1.0.1.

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

Set the package version in `Cargo.toml` to a higher three-part number such as `1.0.1`. Run `cargo check` to refresh `Cargo.lock`, review the changes and update the changelog. Repeat the checks above and publish with the matching tag, such as `v1.0.1`. Verify the offer from an older installation. Sidestep only downloads on request and leaves installation to the user.
