# Using Sidestep

## First launch

Choose one Windows x64 download from [GitHub Releases](https://github.com/knife8435/sidestep/releases). Setup downloads the app for you.

| File | Best for |
| --- | --- |
| `Sidestep-Portable-win-x64.exe` | Running from a single file, including offline |
| `Sidestep-Setup-win-x64.exe` | Installing for your Windows account with a Start menu entry |

The downloads are unsigned. To check that your file matches the published release, run this in PowerShell in your download folder before opening the EXE. Set `$tag` to the version you downloaded and `$file` to the matching filename above. This compares the file with the size and SHA-256 digest reported by GitHub and needs internet access.

```powershell
$tag = 'v1.0.0'
$file = 'Sidestep-Portable-win-x64.exe'
$url = "https://api.github.com/repos/knife8435/sidestep/releases/tags/$tag"
$release = Invoke-RestMethod -Uri $url -ErrorAction Stop
$match = @($release.assets | Where-Object { $_.name -ceq $file -and $_.state -eq 'uploaded' })
if ($release.tag_name -cne $tag -or $match.Count -ne 1) { throw 'Release asset missing or ambiguous' }
$hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256 -ErrorAction Stop).Hash
if ($match[0].size -ne (Get-Item -LiteralPath $file -ErrorAction Stop).Length -or
    $match[0].digest -ne "sha256:$hash") { throw 'Size or SHA-256 verification failed' }
"Verified $file against $tag"
```

- **Portable EXE** · Put the file in its own writable folder and double-click it. You can take the EXE and its `data\` folder with you.
- **Online Setup** · Run Setup and choose whether to add a desktop shortcut. Setup fetches the portable EXE from the same GitHub release and verifies its size and SHA-256 before installing it as `%LOCALAPPDATA%\Programs\Sidestep-Rust\Sidestep.exe`. Keep the `Sidestep.installed` file beside it so Sidestep uses your Windows profile. Open **Sidestep** from Start. The app can run offline after installation.

Both versions include Pip, the image decoder and built-in agent connections. The [guides](../README.md) and [optional adapter scripts](../adapters/README.md) live in the source repository.

Pip starts near the bottom right. Left-click the tray icon to open settings, or right-click it for quick controls. If the icon is hidden, expand the taskbar’s tray overflow. Launching another copy opens settings for the running copy. Quit first to switch between portable and installed versions.

**Done** closes settings and leaves your pet running. **Hide pet** temporarily hides the overlay. **Quit Sidestep** in the tray exits the app.

## Start with Windows

Click **Run at startup** at the bottom left of either settings tab. The switch is off by default. Turn it on to start the pet and tray icon at Windows sign-in with the settings window closed. Turn it off to remove the sign-in shortcut. The separate **Check on startup** option in the tray controls update checks.

The switch adds a shortcut to this exact copy of Sidestep in your Windows Startup folder. The shortcut stays on this PC when you copy a portable profile. Keep the EXE in a stable location, and switch this off before moving or deleting it. To change copies, switch it off in the old copy first. If the old copy is gone, press **Win+R**, enter `shell:startup` and check the target of **Sidestep** before removing a stale shortcut.

If the pet still doesn't start at sign-in, check **Windows Settings → Apps → Startup**. Windows can disable a shortcut separately. If a desktop shortcut named Sidestep already exists, Setup leaves it alone. You can open the new copy from **Start → Sidestep**.

## Put Pip where you want

Hold **Shift** or **Alt** before moving onto the pet, then drag and release the mouse button where the pet should live. Ordinary clicks pass through. For a preset, choose **Left**, **Center** or **Right** under **Home position**. The tray’s **Bring to this screen** helps recover a pet after changing monitors.

Under **Pet**, drag a slider or click its number and type a value. **Enter**, **Tab** or clicking away applies the edit. **Esc** cancels. Turn on **Dodge cursor** to edit the first three controls.

| Control | Default | Range |
| --- | ---: | ---: |
| Trigger distance | 56 px | 0–160 px |
| Dodge speed | 100% | 50–200% |
| Return delay | 1.5 s | 0.25–6 s |
| Pet size | 112 px | 56–280 px |

Pick **System**, **Light** or **Dark** at the bottom of the window. Clickable controls use the Link Select pointer from your current Windows cursor scheme.

![Pet settings in light mode](images/pet.png)

## Bring your own pet

Choose **Import** or drop a file or folder onto settings. Select a pet under **My pets**. **Refresh** rescans the library, including compatible local Codex and Claude pet folders. Removing an imported pet moves Sidestep’s copy to `removed\` and leaves the original alone. See [Import a pet](PETS.md) for supported files, state names and frame timing.

## Optional agent reactions

Open **Agents**, turn on **Activity labels** and click **Working** under **Try a reaction**. This preview lasts about four seconds and works with every integration turned off.

![Agent connections and reaction previews in dark mode](images/agents.png)

1. Choose **Connect** beside Codex, Claude Code or Antigravity. Check the file path in the confirmation. Sidestep backs up an existing settings file beside the original before editing it.
2. Review any new commands in your coding tool. In [Codex Desktop](https://learn.chatgpt.com/docs/hooks) open **Settings → Hooks**. In Codex CLI use `/hooks`. Review and trust only the commands you recognize. Reload the client if needed and submit a fresh prompt.
3. Keep Sidestep running in the same Windows session. Built-in connections call the app with `--signal`, a client and a fixed state. They ignore prompt content and need neither Node.js nor the local API. For the single-file build, keep the original filename or use `Sidestep.exe` so the connection can recognize it.

**Why is my pet quiet during a long task?** A Codex prompt sends one working event. The caption fades after 5.5 seconds. The animation returns to idle after five minutes without a new signal. Individual tool calls do not renew it. Approval, interruption and completion send separate events. A custom pet can also fall back to idle if it has no matching animation.

If you see **Hooks added** but no reaction, try the preview with Pip first. Then run this in PowerShell while Sidestep is open. Set `$app` to the path of the running EXE. For a portable copy, open PowerShell in its folder and use `'.\Sidestep-Portable-win-x64.exe'` or `'.\Sidestep.exe'`.

```powershell
$app = "$env:LOCALAPPDATA\Programs\Sidestep-Rust\Sidestep.exe"
& $app --signal codex working
Start-Sleep -Seconds 3
& $app --signal codex done
```

If these signals work, check the client’s hook review status and executable path. If only the preview works, check that `Reactions` in your settings is enabled. The preview bypasses this setting. **Hooks added** confirms the configuration entries exist. Only the client can confirm they ran.

## Send a local event

Enable **Agents → Local API**. The default address is `http://127.0.0.1:47321/state`. Click the port to change it or the address to copy it. Try this in PowerShell.

```powershell
$event = @{
    source = 'build'
    session = 'demo'
    state = 'working'
    detail = 'Running tests'
    ttl_seconds = 3
} | ConvertTo-Json
Invoke-RestMethod -Uri 'http://127.0.0.1:47321/state' -Method Post -ContentType 'application/json' -Body $event
```

A successful POST returns `{"ok":true}`. After three seconds the pet returns to idle or the next active event. The core states are `idle`, `flee`, `thinking`, `working`, `needs_approval`, `interrupted`, `error` and `done`. Sending `idle` clears the matching source and session. An optional `ttl_seconds` can be any number above 0 through 3600. Keep the JSON body within 8 KiB.

The listener is off by default. It accepts loopback connections without authentication, so other local programs can send statuses while it is enabled. Keep private information out of `detail`. For shell, Node and MCP examples, see the [adapter guide](../adapters/README.md). Use one connection method per client to avoid duplicate events.

## Settings and updates

Changes save automatically. Quit the app before manually changing `preferences.json` or copying its data. A missing or unreadable profile falls back to defaults.

| Mode | Where to find preferences, pets and updates |
| --- | --- |
| Single portable EXE | `data\` beside the EXE, no marker needed |
| Installed app with `Sidestep.installed` | `%LOCALAPPDATA%\Sidestep-Rust\` |

Sidestep checks [GitHub Releases](https://github.com/knife8435/sidestep/releases) on startup at most once every 24 hours. Turn off **Tray → Updates → Check on startup** to disable background checks. **Check for updates** still works manually. An empty `UpdateUrl` disables both kinds of request. The pet works offline.

When a newer version appears, either copy can download the **portable EXE** on request. Sidestep checks the size and SHA-256 against the GitHub release and never runs the file. Back up your profile before replacing the app.

- **Portable EXE** · Choose **Tray → Update to … → Download portable EXE**, then **Show downloaded EXE**. Quit Sidestep and copy the verified EXE over the original, keeping its filename and the existing `data\` folder.
- **Installed app** · Get the new **Online Setup** from [Releases](https://github.com/knife8435/sidestep/releases/latest). [Verify it](#first-launch), quit Sidestep and run Setup so Windows can update the installed version and shortcuts.

## Move or remove Sidestep

Turn off **Run at startup** before moving a copy. Disconnect linked agents so they stop calling the old path, then quit. For a portable copy, move or delete the app folder. Reconnect agents after moving. For an installed copy, open **Windows Settings → Apps → Installed apps**, find **Sidestep** and select **Uninstall**. Uninstall removes the sign-in shortcut for that copy. Your profile stays in `%LOCALAPPDATA%\Sidestep-Rust\` for future installs.
