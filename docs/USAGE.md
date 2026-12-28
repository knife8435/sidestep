# Using Sidestep

This guide covers Sidestep v1.1.1 for Windows x64. If you’re using v1.0.0 or v1.0.1, follow the [manual upgrade steps](#settings-and-updates) first.

## First launch

Choose one Windows x64 download from [GitHub Releases](https://github.com/knife8435/sidestep/releases). Setup downloads the app for you.

| File | Best for |
| --- | --- |
| `Sidestep-Portable-win-x64.exe` | Running from a single file, including offline |
| `Sidestep-Setup-win-x64.exe` | Installing for your Windows account with a Start menu entry |

To check that your file matches the published release, run this in PowerShell in your download folder before opening the EXE. Set `$tag` to the version you downloaded and `$file` to the matching filename above. This compares the file with the size and SHA-256 digest reported by GitHub and needs internet access.

```powershell
$tag = 'v1.1.1'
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

**Done** closes Settings and leaves your pet running. **Hide pet** temporarily hides the overlay. **Quit** in the tray exits the app.

Use **Tab** or **Shift+Tab** to move between controls. The footer identifies the focused control. In the sidebar, use **↑** and **↓** to switch sections. Press **Enter** or **Space** to activate a button, or **←** and **→** to adjust a focused slider.

## Start with Windows

Open **System** and click **Run at startup**. The switch is off by default. Turn it on to start the pet and tray icon at Windows sign-in with Settings closed. Turn it off to remove the sign-in shortcut. The separate **Check on startup** option on the same page controls update checks.

The switch adds a shortcut to this exact copy of Sidestep in your Windows Startup folder. The shortcut stays on this PC when you copy a portable profile. Keep the EXE in a stable location, and switch this off before moving or deleting it. To change copies, switch it off in the old copy first. If the old copy is gone, press **Win+R**, enter `shell:startup` and check the target of **Sidestep** before removing a stale shortcut.

If the pet still doesn't start at sign-in, check **Windows Settings → Apps → Startup**. Windows can disable a shortcut separately. If a desktop shortcut named Sidestep already exists, Setup leaves it alone. You can open the new copy from **Start → Sidestep**.

## Put Pip where you want

Hold **Shift** or **Alt** before moving onto the pet, then drag and release the mouse button where the pet should live. Ordinary clicks pass through. To open the pet’s context menu, hold **Alt** and right-click. **Bring to this screen** in that menu helps recover a pet after changing monitors. For a preset, open **Pet** and choose **Left**, **Center** or **Right** under **Home position**.

For keyboard placement, focus **Pet → Move home**. Each arrow key moves the saved home by 8 logical pixels on the selected monitor. Hold **Shift** for 1 pixel. **Tab** leaves the control. Moving home while Pip is hidden keeps Pip hidden.

Use **Pet** to adjust size and **Behavior** to adjust movement. Drag a slider or click its number and type a value. **Enter**, **Tab** or clicking away applies the edit. **Esc** cancels. Turn on **Dodge cursor** to edit the movement controls.

| Control | Default | Range |
| --- | ---: | ---: |
| Trigger distance | 56 px | 0–160 px |
| Dodge speed | 100% | 50–200% |
| Return delay | 1.5 s | 0.25–6 s |
| Pet size | 112 px | 56–280 px |

![Pet settings in light mode](images/pet.png)

## Appearance and language

Open **System** to choose **System**, **Dark**, **Light**, **Custom** or **Follow Sprite**. The default **System** theme uses the Sidestep logo’s ivory, plum and orange in light and dark palettes that follow Windows. **Dark** and **Light** keep the neutral palettes.

In **Custom**, select the accent, background, panel, border or text value. Enter six hexadecimal digits, with or without the `#`, such as `#2D7964` or `2d7964`. Three-digit shorthand and other invalid edits keep the previous value. Leave a field blank to use its default, or choose **Reset to defaults** to clear all five overrides. Sidestep adjusts colors for readable text and visible controls.

**Follow Sprite** uses a sampled color from the active pet and follows Windows for light or dark surfaces. If the pet has no usable sample, it falls back to the neutral light or dark palette. **High contrast** takes precedence in every theme. The **Live preview** shows the pet using the current UI colors, opacity and motion preference, with swatches for the speech-bubble background and text. Clickable controls use the Link Select pointer from your current Windows cursor scheme.

The language selector offers **System** and **English**. System uses the Windows language when its catalog is available and falls back to English. Messages supplied by coding tools stay in their original language.

## Fullscreen and shortcuts

Open **Settings → Behavior**. **Hide in fullscreen** starts on. When a foreground game, video or presentation fills a monitor, the pet and its caption disappear, even if the pet lives on a different monitor. They return when you leave fullscreen or switch away. If you chose **Hide pet**, the pet stays hidden until you ask to see it again.

**Hide during screenshots** starts on. Press **Print Screen** or **Win+Shift+S** to temporarily hide the pet and any caption. Sidestep watches for Windows screen selection and brings the pet back after you finish or cancel. Manual hiding and fullscreen hiding still apply.

Screenshot detection is best effort and focuses on Windows screenshot shortcuts and Snipping Tool selection. Screen recording and sharing can include the pet whenever it is visible. Use **Hide pet** when you need it out of a recording or share.

Right-click the tray icon to see why Pip disappeared. The pet name gives way to **Hidden during screenshot**, **Hidden in fullscreen** or **Hidden by app rule**, in that order of priority. If you hid Pip yourself, the menu keeps the pet name and offers **Show pet**.

**Battery saver** starts on. When Windows reports battery power, Sidestep checks the pointer and refreshes the animation less often. Dragging stays responsive, and normal timing returns automatically when you plug in. These options save as `HideDuringCapture` and `BatterySaver`.

![Behavior settings with screenshot hiding, battery saver and fullscreen hiding enabled](images/desktop.png)

Both global shortcuts start unassigned and work while Sidestep is running, even with Settings closed.

| Shortcut | What it does |
| --- | --- |
| **Show or hide pet** | Toggles your manual visibility choice. |
| **Bring pet home** | Moves the pet to its saved home and briefly pauses dodging. Fullscreen, screenshot and app rules still control when it appears. |

Select **Set shortcut** and press a combination, or click the modifier buttons before pressing the final key. Use **Ctrl**, **Alt** or both, optionally with **Shift**, plus a letter, a digit or **F1–F11**. For example, try **Ctrl+Alt+H**. **Alt+F4** is reserved. Press **Esc** to cancel. Click **×** to clear a binding, or press **Backspace** or **Delete** while recording.

If a new combination is taken, the previous shortcut keeps working. If a saved binding is **Unavailable** at startup, choose a different combination or release it in the other app and set it again. Sidestep saves these choices as `AutoHide`, `ToggleHotkey` and `SummonHotkey` in `preferences.json`. An empty shortcut string disables that action.

## App rules and accessibility

Under **Settings → Rules**, choose **Add app** and pick a Windows executable. Sidestep hides the pet and its caption while that executable owns the foreground window. Rules match the executable name regardless of case or folder. Two different copies of `game.exe` match the same rule. Switch away to restore the pet if no other hide condition applies. Use **×** to remove a rule. Manual Hide remains in effect until you choose to show the pet.

Turn off **Use app rules** to pause matching without deleting any names. You can edit the list while paused. Turn it back on to check the foreground again. This saves as `AppRulesEnabled` and defaults to on.

Under **Settings → Accessibility**, choose **System**, **On** or **Off** for each preference. **Reduced motion** pauses dodging and shows a still frame for each activity. You can still move the pet manually. A Windows contrast theme always takes precedence, even if **High contrast** is set to **Off** in Sidestep. **On** uses black and white when Windows contrast is inactive. **Pet opacity** applies to the desktop sprite and ranges from 35% to 100%. Click its value to type an exact percentage. Both accessibility preferences default to **System** and opacity defaults to **100%**.

Turn on **Clear on hover** to read beneath a stationary pet. With **Reduced motion** active or **Dodge cursor** off, Pip and the caption disappear as the pointer enters the pet’s square. Move 8 logical pixels clear or hold **Shift** or **Alt** to interact. Activity timers keep running. This option starts off.

**Dodge pause** holds the pet still after you bring it home, move it by keyboard or drop it. Choose 700 ms (default), 2 s or 5 s. This saves as `SummonPauseMs`. The separate **Return delay** controls how long the pet waits after dodging.

## Bring your own pet

Choose **Import** or drop a file or folder onto settings. To [import from Petdex](PETS.md#import-from-petdex), copy a pet page address and choose **Import → Paste Petdex link**. Select a pet under **My pets**. **Refresh** rescans the library, including compatible local Codex and Claude pet folders. Removing an imported pet moves Sidestep’s copy to `removed\` and leaves the original alone. See [Import a pet](PETS.md) for supported files, state names and frame timing.

## Optional agent reactions

Open **Harnesses** and choose **Bubbles** under **Activity**. Click **Waiting** under **Try a reaction** to preview an approval event. It works with every integration turned off.

| Activity | What appears on the desktop |
| --- | --- |
| Off | Pet animations only |
| Labels (default) | A compact status above the pet |
| Bubbles | A speech bubble with the agent, action and optional event detail |

Turn on **State only** to show just the action, such as **Thinking…**, in captions, the live preview and the tray tip. This hides agent names and custom messages immediately and keeps the original expiry time. The switch starts off and remembers your choice while muted.

**Mute bubbles** in the tray toggles the last text style on and off. The pet can still react while text is muted. Sidestep saves `ShowActivity` for visibility and `SpeechBubbles` for the style. Bubbles move below the pet near the top of the screen and disappear during a drag.

| Bubble duration | What to expect |
| --- | --- |
| **Temporary** (default) | Uses the same timing as labels. Most fade after 5.5 seconds. Native permission checks last up to 18 seconds and **Done** lasts up to 4 seconds. |
| **While Active** | Keeps the current bubble until activity expires or clears. Interruption dismisses the bubble, and completion briefly appears before fading. |
| **Always Visible** | Shows the active bubble, or a quiet idle bubble between events. |

An event’s lifetime still limits how long its message can appear. In all modes **Done** lasts up to four seconds, even when an adapter requests a longer animation. The selected mode is saved as `BubbleDuration`.

Bubble colors follow the current sprite frame by default. If that frame is transparent, the bubble and preview swatches use the idle frame. To keep the idle color throughout an animation, choose **Bubbles** and turn on **Steady colors** under **Bubble duration**. If the idle frame also has no usable color, Sidestep uses the theme palette. High contrast always uses its own palette for readable text.

| Sprite-matched bubble | High-contrast bubble |
| --- | --- |
| ![Working message with a warm sprite tint](images/bubble-sprite.png) | ![Working message in black and white](images/bubble-contrast.png) |

**Which coding tools work with bubbles?** Every event source uses the same display settings. Sidestep has **Connect** buttons for Codex, Claude Code and Antigravity. Their standard hooks send the agent and action. Other tools can use a [command hook or MCP adapter](../adapters/README.md) or [send a local event](#send-a-local-event) with a short public status.

![Harness connections and reaction preview](images/agents.png)

1. Choose **Connect** beside Codex, Claude Code or Antigravity. Check the file path in the confirmation. Sidestep backs up an existing settings file beside the original before editing it.
2. Review any new commands in your coding tool. In [Codex Desktop](https://learn.chatgpt.com/docs/hooks) open **Settings → Hooks**. In Codex CLI use `/hooks`. Review and trust only the commands you recognize. Reload the client if needed and submit a fresh prompt.
3. Keep Sidestep running in the same Windows session. Built-in connections use the Sidestep EXE directly and need neither Node.js nor the local API. For the single-file build, keep the original filename or use `Sidestep.exe` so the connection can recognize it.

Hover over **Connect** or **Disconnect**, or focus it with **Tab**. The footer reports whether Sidestep has received a native signal for that client during this run. A receipt confirms delivery only. It resets on restart or after a successful connection change. **Try a reaction** and local API events do not count.

### Codex connections

![Simulated Codex command in the System theme with While Active selected and the local API off](images/codex.png)

- **New connection** adds four standard `--signal` hooks for prompt submission, permission checks, interruption and completion. It also adds four `--codex-event` hooks for model requests and tool use.
- **Existing connection** keeps its four standard hooks. Choose **Harnesses → Add more activity labels** to add the extra hooks without rewriting those four. If the page says **Additional activity labels enabled**, you already have them.

Review new commands in Codex and start a fresh **local** thread. Sidestep chooses fixed labels from the event type, tool name and request status. It never forwards prompts, command contents, paths, tool output or reasoning. A dedicated file reader can show **Reading files…**. A shell command that reads a file shows **Running a command…**. Unknown tools show **Working…**, and hosted search can bypass local hooks.

**Checking permissions…** means Codex started a permission check. With **Approve for me**, the reviewer can resolve it automatically. Check Codex itself to see whether it needs a decision from you. Claude Code and HTTP approval events keep their original wording.

**Why is my pet quiet during a long task?** The four standard hooks send **Working…** once per prompt. The extra hooks provide updates between the prompt and completion. Choose **While Active** to keep the current bubble visible, or **Always Visible** to also show Idle between tasks. Native signals carry no thread ID, so overlapping threads can replace each other's status.

**Harnesses → Work timeout** sets how long the animation and active bubble can continue without another progress event. Choose 5 (default), 15 or 30 minutes. Each new work event uses the current choice and renews the deadline. A silent task can still time out. This saves as `WorkTimeoutMinutes`. Approval checks have a separate two-minute limit. Temporary text, preview reactions, completion and explicit HTTP lifetimes keep their own timers.

**Older Windows connection failing in PowerShell?** If the command starts with `"C:/`, PowerShell treats the quoted path as a string and rejects `--signal`. In Sidestep, choose **Disconnect**, then **Connect** for Codex. Review the commands and start a new local thread. The corrected form keeps the drive prefix outside the quotes, as in `C:/"Desktop Pets/Sidestep.exe" --signal codex working`.

If you see **Hooks added** but no reaction, try the preview with Pip first. Then run this in PowerShell while Sidestep is open. Set `$app` to the path of the running EXE. For a portable copy, open PowerShell in its folder and use `'.\Sidestep-Portable-win-x64.exe'` or `'.\Sidestep.exe'`.

```powershell
$app = "$env:LOCALAPPDATA\Programs\Sidestep-Rust\Sidestep.exe"
& $app --signal codex working
Start-Sleep -Seconds 3
& $app --signal codex done
```

If these signals work, check the client’s hook review status and executable path. If only the preview works, check that `Reactions` in your settings is enabled. The preview bypasses this setting. **Hooks added** confirms the configuration entries exist. Only the client can confirm they ran.

## Send a local event

Enable **Harnesses → Local API**. The default address is `http://127.0.0.1:47321/state`. Click the port to change it or the address to copy it.

This endpoint accepts POST requests only. Opening it in a browser sends GET and returns HTTP 404 with `{"ok":false}` even when the pet is reacting. A successful POST acknowledges receipt. A delayed request that a newer update already superseded can be acknowledged without replaying it. To check built-in hooks, watch the pet or, with captions enabled, the tray tooltip.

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

A successful POST returns `{"ok":true}`. After three seconds the pet returns to idle or the next active event. Supported states include `idle`, `flee`, `thinking`, `working`, `reading`, `editing`, `running`, `searching`, `delegating`, `reviewing`, `needs_approval`, `interrupted`, `error` and `done`. Sending `idle` clears the matching source and session. An optional `ttl_seconds` can be any number above 0 through 3600. Keep the JSON body within 8 KiB.

The listener is off by default. It accepts loopback connections without authentication, so other local programs can send statuses while it is enabled. For Codex (including CLI and Desktop) and Claude Code, Sidestep accepts only the preset's fixed messages for each state. Other details from these clients fall back to the generic state label. Other sources can show their own public `detail` as written. Keep personal information out of every field. For shell, Node and MCP examples, see the [adapter guide](../adapters/README.md). Use one connection method per client to avoid duplicate events.

## Settings and updates

Changes save automatically. Quit the app before manually changing `preferences.json` or copying its data.

| Mode | Where to find preferences, pets and updates |
| --- | --- |
| Single portable EXE | `data\` beside the EXE, no marker needed |
| Installed app with `Sidestep.installed` | `%LOCALAPPDATA%\Sidestep-Rust\` |

**Preference recovery** · A missing profile starts with defaults. Sidestep keeps valid settings when an individual field is invalid. If the entire file is malformed, Sidestep starts with defaults and backs up the original beside it as `preferences.json.bak` before replacing it. Later backups can have numbered names such as `preferences.json.1.bak`.

If you see **Could not save preferences**, check that the file and folder are writable. Sidestep retries while running. **Preferences recovered** means a profile that was unreadable at launch is available again. Restart Sidestep to load it. Changes from the temporary session cannot be saved over the recovered profile.

Sidestep checks [GitHub Releases](https://github.com/knife8435/sidestep/releases) on startup at most once every 24 hours. Turn off **System → Check on startup** to disable background checks. **Check for updates** still works manually. An empty `UpdateUrl` disables both kinds of request. The pet works offline.

**Coming from v1.0.0 or v1.0.1?** Download v1.1.1 manually. Support for four-part hotfix tags starts with v1.0.2. [Verify the download](#first-launch) and quit Sidestep from the tray. For Portable, replace the EXE under the same name and keep `data\`. For an installed copy, run the matching Online Setup.

**Coming from v1.0.2–v1.1.0.1?** Choose **Tray → Updates → Check for updates**. In v1.1.0 and v1.1.0.1, you can also check from **System**. Select the offered version, choose **Update and restart** and confirm. Sidestep rechecks the GitHub release and verifies the download’s size, Windows x64 format and SHA-256 digest. A changed release, failed download or checksum mismatch stops the update before replacement.

- **Portable** keeps the EXE name, `data\` and any `Sidestep.portable` marker. Sidestep restarts from the new EXE and tries to restore the old one if launch fails. For manual recovery, quit the app, move the new EXE aside and copy `data\updates\<version>\previous.bak` back to the original EXE path and filename.
- **Installed** opens the verified Setup and closes Sidestep. Setup downloads the matching app, checks it against the digest embedded in Setup, then upgrades and verifies the installation before restarting Sidestep. If you cancel, reopen Sidestep from Start. If Windows asks for a reboot, restart Windows first.

If verification keeps failing, quit Sidestep and move the cached EXE out of `updates\<version>\` in your profile. Keep any `previous.bak`. Reopen Sidestep and check again. Custom update feeds and unmarked development builds only offer **Download portable EXE** and **Show downloaded EXE**.

## Move or remove Sidestep

Turn off **Run at startup** before moving a copy. Disconnect linked agents so they stop calling the old path, then quit. For a portable copy, move or delete the app folder. Reconnect agents after moving. For an installed copy, open **Windows Settings → Apps → Installed apps**, find **Sidestep** and select **Uninstall**. Uninstall removes the sign-in shortcut for that copy. Your profile stays in `%LOCALAPPDATA%\Sidestep-Rust\` for future installs.
