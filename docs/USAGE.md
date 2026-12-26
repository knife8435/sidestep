# Using Sidestep

## First launch

Download **`Sidestep-Portable-win-x64.zip`** and **`SHA256SUMS.txt`** from the same [GitHub release](https://github.com/knife8435/sidestep/releases). Sidestep is a portable, unsigned Windows x64 app. To check the ZIP before opening it, run this in PowerShell in your download folder.

```powershell
$zip = 'Sidestep-Portable-win-x64.zip'
$expected = ((Get-Content .\SHA256SUMS.txt -Raw).Trim() -split '\s+')[0]
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $expected) { throw 'Checksum mismatch' }
'ZIP matches the release checksum'
```

Extract the entire ZIP into a writable folder and run **Sidestep.exe**. Pip starts near the bottom right. Left-click the tray icon to open settings, or right-click it for quick controls. If the icon is hidden, expand the taskbar’s tray overflow. Launching the app again opens settings for the running copy.

**Done** closes settings and leaves your pet running. **Hide pet** temporarily hides the overlay. **Quit Sidestep** in the tray exits the app.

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
3. Keep Sidestep running in the same Windows session. Built-in connections invoke `Sidestep.exe --signal` with a client and a fixed state. They ignore prompt content and need neither Node.js nor the local API.

**Why is my pet quiet during a long task?** A Codex prompt sends one working event. The caption fades after 5.5 seconds. The animation returns to idle after five minutes without a new signal. Individual tool calls do not renew it. Approval, interruption and completion send separate events. A custom pet can also fall back to idle if it has no matching animation.

If you see **Hooks added** but no reaction, try the preview with Pip first. Then run this from the extracted folder in PowerShell while Sidestep is open.

```powershell
.\Sidestep.exe --signal codex working
Start-Sleep -Seconds 3
.\Sidestep.exe --signal codex done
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
| `Sidestep.portable` beside the EXE | `data\` in the extracted folder |
| No marker file | `%LOCALAPPDATA%\Sidestep-Rust\` |

Sidestep checks [GitHub Releases](https://github.com/knife8435/sidestep/releases) on startup at most once every 24 hours. Turn off **Tray → Updates → Check on startup** to disable background checks. **Check for updates** still works manually. An empty `UpdateUrl` disables both kinds of request. The pet works offline.

When a newer version appears, choose **Update to … → Download portable ZIP**. After the SHA-256 check succeeds, choose **Show downloaded ZIP**. Sidestep never runs the download. Back up `data\`, quit the app, then extract the verified files into the same folder, keeping your data. The portable archive does not contain a profile.

**Moving or removing Sidestep** · Disconnect any linked agents first so they stop calling the old path. Quit, then move the folder or delete the portable copy when you no longer need its data. Reconnect agents after moving. In standard mode your AppData profile stays separate.
