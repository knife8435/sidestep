# Dot-sourced only by setup-msi.ps1 -Verify. Mirror the bootstrapper layout
# next to the pending MSI, then use non-installing Windows Installer sessions.
# Do not call InstallInitialize, ExecuteAction, InstallFiles or msiexec.
if ($MyInvocation.InvocationName -ne '.' -or !$pending -or !$installer) {
    throw 'Use setup-msi.ps1 -Verify to run this test.'
}
function Read-SidestepTable([string]$Table,[string[]]$Columns) {
    $query = 'SELECT `' + ($Columns -join '`,`') + '` FROM `' + $Table + '`'
    $view = Invoke-SidestepMsi $db OpenView @([string]$query)
    try {
        [void](Invoke-SidestepMsi $view Execute)
        while ($null -ne ($record = Invoke-SidestepMsi $view Fetch)) {
            try {
                $result = @{}
                for ($i=0; $i -lt $Columns.Count; ++$i) {
                    $result[$Columns[$i]] = Invoke-SidestepMsi $record StringData @([int]($i+1)) GetProperty
                }
                [pscustomobject]$result
            } finally { Close-SidestepMsi $record }
        }
    } finally {
        [void](Invoke-SidestepMsi $view Close)
        Close-SidestepMsi $view
    }
}

foreach ($entry in $entries.GetEnumerator()) {
    $copy = Join-Path $stage $entry.Key
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($copy))
    Copy-Item -LiteralPath $entry.Value.FullName -Destination $copy
}
$db = Invoke-SidestepMsi $installer OpenDatabase @([string]$pending,0)
try {
    $info = Invoke-SidestepMsi $db SummaryInformation 0 GetProperty
    try {
        if ((Invoke-SidestepMsi $info Property 15 GetProperty) -ne 8 -or
            (Invoke-SidestepMsi $info Property 7 GetProperty) -ne 'x64;1033') {
            throw 'MSI must use x64, long source names, loose files and per-user installation.'
        }
    } finally { Close-SidestepMsi $info }
    $media = @(Read-SidestepTable Media DiskId,LastSequence,Cabinet)
    if ($media.Count -ne 1 -or $media[0].Cabinet -or [int]$media[0].LastSequence -ne $payload.Count) {
        throw 'Unexpected MSI media.'
    }
    $upgrades = @(Read-SidestepTable Upgrade UpgradeCode,VersionMin,VersionMax,Attributes,ActionProperty)
    $old = $upgrades | Where-Object ActionProperty -eq 'PREVIOUS'
    $new = $upgrades | Where-Object ActionProperty -eq 'NEWER'
    $expectedMsiVersion = $exeVersion.ToString(3)
    if ($upgrades.Count -ne 2 -or $old.UpgradeCode -ne $upgradeCode -or $new.UpgradeCode -ne $upgradeCode -or
        $version -ne $expectedMsiVersion -or $old.VersionMin -or $old.VersionMax -ne $version -or $old.Attributes -ne '513' -or
        $new.VersionMax -or $new.VersionMin -ne $version -or $new.Attributes -ne '2') {
        throw 'Wrong Rust upgrade family or version bounds.'
    }
    $shortcuts = @(Read-SidestepTable Shortcut Component_,Directory_,Name,Target,WkDir)
    if ($shortcuts.Count -ne 2) { throw 'Expected Start and optional desktop shortcuts.' }
    foreach ($link in $shortcuts) {
        $where = switch ($link.Component_) {
            'StartLink' { 'SidestepMenu' }
            'DeskLink' { 'DesktopFolder' }
            default { throw 'Unexpected shortcut component.' }
        }
        if ($link.Directory_ -ne $where -or $link.Name.Split('|')[-1] -cne 'Sidestep' -or
            $link.Target -ne '[#Sidestep]' -or $link.WkDir -ne 'INSTALLFOLDER') { throw "Invalid $where shortcut." }
    }
    $keys = @(Read-SidestepTable Registry Registry,Root,Key,Name,Component_)
    if ($keys.Count -ne $components.Count) { throw 'Unexpected registry row count.' }
    foreach ($key in $keys) {
        if ($key.Root -ne '1' -or $key.Key -ne 'Software\Sidestep-Rust\Installer' -or
            $key.Name -ne $key.Component_ -or $key.Registry -ne "Reg$($key.Component_)") {
            throw 'Unexpected registry target.'
        }
    }
    $paths = @{}
    foreach ($item in (Read-SidestepTable Component Component,Directory_,KeyPath)) {
        if ($item.KeyPath -ne "Reg$($item.Component)") { throw 'Missing HKCU key path.' }
        $paths[$item.Component] = $item.Directory_
    }
    $fileTable = @(Read-SidestepTable File File,Component_,FileName,FileSize,Attributes,Version,Sequence)
    $binaryRow = $fileTable | Where-Object File -eq 'Sidestep'
    $markerRow = $fileTable | Where-Object File -eq 'InstalledMarker'
    if ($fileTable.Count -ne 2 -or $paths.App -cne 'INSTALLFOLDER' -or
        $binaryRow.Component_ -cne 'App' -or $binaryRow.Sequence -ne '1' -or
        $binaryRow.FileName -cne 'Sidestep.exe' -or $binaryRow.Version -ne $exeVersion.ToString() -or
        $markerRow.Component_ -cne 'App' -or $markerRow.Sequence -ne '2' -or
        $markerRow.FileName.Split('|')[-1] -cne 'Sidestep.installed' -or $markerRow.Version) {
        throw 'The App component must contain the release EXE and its installed-mode marker.'
    }
    $hashes = @(Read-SidestepTable MsiFileHash File_,Options,HashPart1,HashPart2,HashPart3,HashPart4)
    if ($hashes.Count -ne 1 -or $hashes[0].File_ -cne 'InstalledMarker' -or $hashes[0].Options -ne '0') {
        throw 'Missing Windows Installer hash for the installed-mode marker.'
    }
    $hash = Invoke-SidestepMsi $installer FileHash @([string](Join-Path $stage 'Sidestep.installed'),0)
    try {
        foreach ($i in 1..4) {
            if ([int]$hashes[0]."HashPart$i" -ne (Invoke-SidestepMsi $hash IntegerData @([int]$i) GetProperty)) {
                throw 'Windows Installer hash differs from the staged marker.'
            }
        }
    } finally { Close-SidestepMsi $hash }
    # Remove only the empty install and menu folders. The user's profile,
    # imported pets and unrelated files must never be wildcard targets.
    $folders = @(Read-SidestepTable RemoveFile Component_,FileName,DirProperty,InstallMode)
    if ($folders.Count -ne 2 -or 'INSTALLFOLDER' -notin $folders.DirProperty -or
        'SidestepMenu' -notin $folders.DirProperty) {
        throw 'Unexpected directory cleanup scope.'
    }
    foreach ($folder in $folders) {
        if ($folder.FileName -or $folder.InstallMode -ne '2' -or $paths[$folder.Component_] -ne $folder.DirProperty) {
            throw 'Only empty component folders may be removed on uninstall.'
        }
    }
    $cleanup = @(Read-SidestepTable CustomAction Action,Type,Source,Target)
    $schedule = @(Read-SidestepTable InstallExecuteSequence Action,Condition,Sequence)
    $entry = $schedule | Where-Object Action -eq 'RemoveStartupLink'
    if ($cleanup.Count -ne 1 -or $cleanup[0].Action -ne 'RemoveStartupLink' -or
        $cleanup[0].Source -ne 'Sidestep' -or $cleanup[0].Type -ne '1106' -or
        $cleanup[0].Target -cne '--remove-startup' -or
        $entry.Condition -cne 'Installed AND REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE' -or
        [int]$entry.Sequence -le [int]($schedule | Where-Object Action -eq 'InstallInitialize').Sequence -or
        [int]$entry.Sequence -ge [int]($schedule | Where-Object Action -eq 'RemoveFiles').Sequence) {
        throw 'Startup link cleanup must apply only to explicit uninstalls before the EXE is removed.'
    }
    $upgradeCondition = (Read-SidestepTable LaunchCondition Condition | Where-Object Condition -like '*NEWER*').Condition
} finally { Close-SidestepMsi $db }

$uiLevel = Invoke-SidestepMsi $installer UILevel @() GetProperty
try {
    Invoke-SidestepMsi $installer UILevel 2 SetProperty
    foreach ($desktop in $false,$true) {
        # 1 = msiOpenPackageFlagsIgnoreMachineState. The file path lets
        # Windows Installer derive source directories exactly as at install.
        $session = Invoke-SidestepMsi $installer OpenPackage @([string]$pending,1)
        try {
            if ($desktop) { Invoke-SidestepMsi $session Property @('DESKTOPSHORTCUT','1') SetProperty }
            foreach ($action in 'LaunchConditions','CostInitialize','FileCost','CostFinalize') {
                if ((Invoke-SidestepMsi $session DoAction @([string]$action)) -ne 1) { throw "MSI action $action failed." }
            }
            $local = Invoke-SidestepMsi $session Property 'LocalAppDataFolder' GetProperty
            $dest = Invoke-SidestepMsi $session Property 'INSTALLFOLDER' GetProperty
            $programs = Invoke-SidestepMsi $session Property 'ProgramMenuFolder' GetProperty
            $menu = Invoke-SidestepMsi $session Property 'SidestepMenu' GetProperty
            if ($menu.TrimEnd('\') -ne (Join-Path $programs 'Sidestep')) {
                throw 'Start menu shortcut must have its own Sidestep folder.'
            }
            if ((Invoke-SidestepMsi $session Property 'ALLUSERS' GetProperty) -or
                (Invoke-SidestepMsi $session Property 'ARPNOREMOVE' GetProperty) -or
                (Invoke-SidestepMsi $session Property 'ProductVersion' GetProperty) -ne $version -or
                (Invoke-SidestepMsi $session Property 'ProductName' GetProperty) -ne 'Sidestep' -or
                $dest.TrimEnd('\') -ne (Join-Path $local 'Programs\Sidestep-Rust')) {
                throw "Unexpected installed product or location $dest."
            }
            foreach ($id in $componentNames) {
                $active = (Invoke-SidestepMsi $session ComponentRequestState @([string]$id) GetProperty) -eq 3
                if ($active -ne ($id -ne 'DeskLink' -or $desktop)) { throw "Wrong install state for $id." }
            }
            $record = Invoke-SidestepMsi $installer CreateRecord 0
            try {
                foreach ($row in $fileTable) {
                    $relative = $payload[$row.File]
                    $folder = $paths[$row.Component_]
                    $directory = Invoke-SidestepMsi $session SourcePath @([string]$folder) GetProperty
                    $src = Join-Path $directory $row.FileName.Split('|')[-1]
                    if ($src -cne (Join-Path $stage $relative) -or $row.Attributes -ne '512' -or
                        [int]$row.FileSize -ne $entries[$relative].Length -or
                        (Get-FileHash -LiteralPath $src).Hash -ne (Get-FileHash -LiteralPath $entries[$relative].FullName).Hash) {
                        throw "Wrong source file or metadata for $relative."
                    }
                    Invoke-SidestepMsi $record StringData @(0,"[#$($row.File)]") SetProperty
                    $target = Invoke-SidestepMsi $session FormatRecord @($record)
                    if ($target -cne (Join-Path $dest $relative)) { throw "Wrong target path for $relative." }
                }
            } finally { Close-SidestepMsi $record }
            Invoke-SidestepMsi $session Property @('NEWER',$productCode) SetProperty
            if ((Invoke-SidestepMsi $session EvaluateCondition @([string]$upgradeCondition)) -ne 0) {
                throw 'The downgrade condition accepted an older build.'
            }
            # Evaluate only the condition. Do not invoke the cleanup action.
            Invoke-SidestepMsi $session Property @('Installed','1') SetProperty
            if ((Invoke-SidestepMsi $session EvaluateCondition @([string]$entry.Condition)) -ne 0) {
                throw 'Maintenance must preserve the startup shortcut.'
            }
            Invoke-SidestepMsi $session Property @('REMOVE','ALL') SetProperty
            if ((Invoke-SidestepMsi $session EvaluateCondition @([string]$entry.Condition)) -ne 1) {
                throw 'Explicit uninstall must clean up the startup shortcut.'
            }
            Invoke-SidestepMsi $session Property @('UPGRADINGPRODUCTCODE',$productCode) SetProperty
            if ((Invoke-SidestepMsi $session EvaluateCondition @([string]$entry.Condition)) -ne 0) {
                throw 'An upgrade must preserve the startup shortcut.'
            }
        } finally { Close-SidestepMsi $session }
    }
} finally { Invoke-SidestepMsi $installer UILevel @([int]$uiLevel) SetProperty }
Write-Output "Verified $($payload.Count) MSI sources and targets, upgrade and uninstall rules, HKCU and both shortcut choices."
