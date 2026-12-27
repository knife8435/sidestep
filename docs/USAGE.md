# Using Sidestep

This guide covers Sidestep v1.0.4 for Windows x64. If you’re using v1.0.0, follow the [manual upgrade steps](#settings-and-updates) first.

## First launch

Choose one Windows x64 download from [GitHub Releases](https://github.com/knife8435/sidestep/releases). Setup downloads the app for you.

| File | Best for |
| --- | --- |
| `Sidestep-Portable-win-x64.exe` | Running from a single file, including offline |
| `Sidestep-Setup-win-x64.exe` | Installing for your Windows account with a Start menu entry |

The downloads are unsigned. To check that your file matches the published release, run this in PowerShell in your download folder before opening the EXE. Set `$tag` to the version you downloaded and `$file` to the matching filename above. This compares the file with the size and SHA-256 digest reported by GitHub and needs internet access.

```powershell
$tag = 'v1.0.4'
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

Click **Run at startup** at the bottom left of Settings. The switch is off by default. Turn it on to start the pet and tray icon at Windows sign-in with the settings window closed. Turn it off to remove the sign-in shortcut. The separate **Check on startup** option in the tray controls update checks.

The switch adds a shortcut to this exact copy of Sidestep in your Windows Startup folder. The shortcut stays on this PC when you copy a portable profile. Keep the EXE in a stable location, and switch this off before moving or deleting it. To change copies, switch it off in the old copy first. If the old copy is gone, press **Win+R**, enter `shell:startup` and check the target of **Sidestep** before removing a stale shortcut.

If the pet still doesn't start at sign-in, check **Windows Settings → Apps → Startup**. Windows can disable a shortcut separately. If a desktop shortcut named Sidestep already exists, Setup leaves it alone. You can open the new copy from **Start → Sidestep**.

## Put Pip where you want

Hold **Shift** or **Alt** before moving onto the pet, then drag and release the mouse button where the pet should live. Ordinary clicks pass through. To open the pet’s context menu, hold **Alt** and right-click. For a preset, choose **Left**, **Center** or **Right** under **Home position**. The tray’s **Bring to this screen** helps recover a pet after changing monitors.

Under **Pet**, drag a slider or click its number and type a value. **Enter**, **Tab** or clicking away applies the edit. **Esc** cancels. Turn on **Dodge cursor** to edit the first three controls.

| Control | Default | Range |
| --- | ---: | ---: |
| Trigger distance | 56 px | 0–160 px |
| Dodge speed | 100% | 50–200% |
| Return delay | 1.5 s | 0.25–6 s |
| Pet size | 112 px | 56–280 px |

Pick **System**, **Light** or **Dark** at the bottom of the window. Clickable controls use the Link Select pointer from your current Windows cursor scheme.

![Pet settings in light mode](images/pet.png)

## Fullscreen and shortcuts

Open **Settings → Desktop**. **Hide in fullscreen** starts on. When a foreground game, video or presentation fills a monitor, the pet and its activity label disappear. They return when you leave fullscreen or switch away. If you chose **Hide pet**, the pet stays hidden until you ask to see it again.

**Hide during screenshots** starts on. Press **Print Screen** or **Win+Shift+S** to temporarily hide the pet and any caption. Sidestep watches for Windows screen selection and brings the pet back after you finish or cancel. Manual hiding and fullscreen hiding still apply.

Sidestep also asks Windows to omit the overlays from supported screenshots, recordings and screen shares, including captures that start before the selector appears. This works on a best-effort basis. Some tools can still include the pet. Turn the option off to include the pet in recordings. Hide the pet manually when you need to be sure it stays out of a capture.

**Battery saver** starts on. When Windows reports battery power, Sidestep checks the pointer and refreshes the animation less often. Dragging stays responsive, and normal timing returns automatically when you plug in. These options save as `HideDuringCapture` and `BatterySaver`.

![Desktop settings with screenshot hiding, battery saver and fullscreen hiding enabled](images/desktop.png)

Both global shortcuts start unassigned and work while Sidestep is running, even with Settings closed.

| Shortcut | What it does |
| --- | --- |
| **Show or hide pet** | Toggles your manual visibility choice. |
| **Bring pet home** | Moves the pet to its saved home and briefly pauses dodging. Fullscreen, screenshot and app rules still control when it appears. |

Select **Set shortcut** and press a combination, or click the modifier buttons before pressing the final key. Use **Ctrl**, **Alt** or both, optionally with **Shift**, plus a letter, a digit or **F1–F11**. For example, try **Ctrl+Alt+H**. **Alt+F4** is reserved. Press **Esc** to cancel. Click **×** to clear a binding, or press **Backspace** or **Delete** while recording.

If a new combination is taken, the previous shortcut keeps working. If a saved binding is **Unavailable** at startup, choose a different combination or release it in the other app and set it again. Sidestep saves these choices as `AutoHide`, `ToggleHotkey` and `SummonHotkey` in `preferences.json`. An empty shortcut string disables that action.

## App rules and accessibility

Under **Settings → Desktop → App rules**, choose **Add app** and pick a Windows executable. Sidestep hides the pet and its caption while that executable owns the foreground window. Rules match the executable name regardless of case or folder. Two different copies of `game.exe` match the same rule. Switch away to restore the pet if no other hide condition applies. Use **×** to remove a rule. Manual Hide remains in effect until you choose to show the pet.

Under **Settings → Desktop → Accessibility**, choose **System**, **On** or **Off** for each preference. **Reduced motion** pauses dodging and shows a still frame for each activity. You can still move the pet manually. **High contrast** uses Windows contrast colors when available and uses a black-and-white palette otherwise. **Pet opacity** applies to the desktop sprite and ranges from 35% to 100%. Click its value to type an exact percentage. Both accessibility preferences default to **System** and opacity defaults to **100%**.

## Bring your own pet

Choose **Import** or drop a file or folder onto settings. To [import from Petdex](PETS.md#import-from-petdex), copy a pet page address and choose **Import → Paste Petdex link**. Select a pet under **My pets**. **Refresh** rescans the library, including compatible local Codex and Claude pet folders. Removing an imported pet moves Sidestep’s copy to `removed\` and leaves the original alone. See [Import a pet](PETS.md) for supported files, state names and frame timing.

## Optional agent reactions

Open **Agents** and choose **Bubbles** under **Activity**. Click **Waiting** under **Try a reaction** for a four-second preview. It works with every integration turned off. In v1.0.2, enable **Activity labels** instead.

| Activity | What appears on the desktop |
| --- | --- |
| Off | Pet animations only |
| Labels (default) | A compact status above the pet |
| Bubbles | A speech bubble with the agent, action and optional event detail |

The tray toggles the last text style on and off. Sidestep saves `ShowActivity` for visibility and `SpeechBubbles` for the style. Bubbles move below the pet near the top of the screen. They disappear during a drag and follow the same timing as labels. Most last 5.5 seconds and approval requests last up to 18 seconds. A shorter event lifetime or an idle signal can dismiss them sooner.

Bubble colors follow the visible pixels of the current sprite frame. If there is no usable color, Sidestep uses the theme palette. High contrast always uses its own palette for readable text.

**Which coding tools work with bubbles?** Every event source uses the same display settings. Sidestep has **Connect** buttons for Codex, Claude Code and Antigravity. Their built-in hooks send the agent and action. For another tool, configure a [command hook or MCP adapter](../adapters/README.md) or [send a local event](#send-a-local-event) with optional `detail` text. Sidestep only displays events it receives. It never reads your conversations.

![Agent connections and reaction previews in dark mode](images/agents.png)

1. Choose **Connect** beside Codex, Claude Code or Antigravity. Check the file path in the confirmation. Sidestep backs up an existing settings file beside the original before editing it.
2. Review any new commands in your coding tool. In [Codex Desktop](https://learn.chatgpt.com/docs/hooks) open **Settings → Hooks**. In Codex CLI use `/hooks`. Review and trust only the commands you recognize. Reload the client if needed and submit a fresh prompt.
3. Keep Sidestep running in the same Windows session. Built-in connections call the app with `--signal`, a client and a fixed state. They ignore prompt content and need neither Node.js nor the local API. For the single-file build, keep the original filename or use `Sidestep.exe` so the connection can recognize it.

**Upgrading an older Codex connection on Windows?** If a trusted command starts with `"C:/`, PowerShell treats the quoted path as a string and rejects `--signal`. In the updated Sidestep build, choose **Disconnect**, then **Connect** for Codex. Review the four commands in Codex and start a new local thread. An existing thread may keep the older commands. The new form looks like `C:/"Desktop Pets/Sidestep.exe" --signal codex working`. The drive prefix stays outside the quotes. The completion hook waits for delivery before a one-shot `codex exec` exits.

**Why is my pet quiet during a long task?** The built-in Codex connection sends a working event per prompt. Its caption fades after 5.5 seconds. A repeat after the caption fades shows it again. The animation returns to idle after five minutes without another signal. Approval, interruption and completion send separate events. For tool and model updates, use the [optional HTTP preset](../adapters/HOOKS.md#codex-cli-and-desktop) instead. Local commands require a local Codex thread. A custom pet can also fall back to idle if it has no matching animation.

If you see **Hooks added** but no reaction, try the preview with Pip first. Then run this in PowerShell while Sidestep is open. Set `$app` to the path of the running EXE. For a portable copy, open PowerShell in its folder and use `'.\Sidestep-Portable-win-x64.exe'` or `'.\Sidestep.exe'`.

```powershell
$app = "$env:LOCALAPPDATA\Programs\Sidestep-Rust\Sidestep.exe"
& $app --signal codex working
Start-Sleep -Seconds 3
& $app --signal codex done
```

If these signals work, check the client’s hook review status and executable path. If only the preview works, check that `Reactions` in your settings is enabled. The preview bypasses this setting. **Hooks added** confirms the configuration entries exist. Only the client can confirm they ran.

## Send a local event

Enable **Agents → Local API**. The default address is `http://127.0.0.1:47321/state`. Click the port to change it or the address to copy it.

This endpoint accepts POST requests only. Opening it in a browser sends GET and returns HTTP 404 with `{"ok":false}` even when the pet is reacting. A successful POST acknowledges that Sidestep queued the event. To check built-in hooks, watch the pet or the tray tooltip.

Try a three-second event in PowerShell.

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

**Coming from v1.0.0?** Upgrade manually to [v1.0.4](https://github.com/knife8435/sidestep/releases/tag/v1.0.4). [Verify the download](#first-launch) and quit Sidestep from the tray. For Portable, replace the EXE under the same name and keep `data\`. For an installed copy, run the matching Online Setup.

**Coming from v1.0.1–v1.0.3?** Choose **Tray → Updates → Check for updates**. Reopen the tray menu and choose **Update to 1.0.4 → Update and restart**. Confirm the version to begin. Sidestep rechecks the GitHub release and verifies the download’s size, Windows x64 format and SHA-256 digest. A changed release, failed download or checksum mismatch stops the update before replacement. Starting with v1.0.2, this also works for four-part hotfix tags.

- **Portable** keeps the EXE name, `data\` and any `Sidestep.portable` marker. Sidestep restarts from the new EXE and tries to restore the old one if launch fails. For manual recovery, quit the app, move the new EXE aside and copy `data\updates\<version>\previous.bak` back to the original EXE path and filename.
- **Installed** opens the verified Setup and closes Sidestep. Setup downloads the matching app, checks it against the digest embedded in Setup, then upgrades and verifies the installation before restarting Sidestep. If you cancel, reopen Sidestep from Start. If Windows asks for a reboot, restart Windows first.

If verification keeps failing, quit Sidestep and move the cached EXE out of `updates\<version>\` in your profile. Keep any `previous.bak`. Reopen Sidestep and check again. Custom update feeds and unmarked development builds only offer **Download portable EXE** and **Show downloaded EXE**.

## Move or remove Sidestep

Turn off **Run at startup** before moving a copy. Disconnect linked agents so they stop calling the old path, then quit. For a portable copy, move or delete the app folder. Reconnect agents after moving. For an installed copy, open **Windows Settings → Apps → Installed apps**, find **Sidestep** and select **Uninstall**. Uninstall removes the sign-in shortcut for that copy. Your profile stays in `%LOCALAPPDATA%\Sidestep-Rust\` for future installs.
