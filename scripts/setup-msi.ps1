#Requires -Version 7.0
# Author the small per-user MSI bundled into Sidestep's web installer.
# Stage the release EXE as Sidestep.exe alongside the installed-mode marker.
# Setup reconstructs these two files beside the embedded MSI after verification.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Files,
    [Parameter(Mandatory)][string]$OutputPath,
    [switch]$Verify
)
$ErrorActionPreference = 'Stop'
$Files = [IO.Path]::TrimEndingDirectorySeparator((Resolve-Path -LiteralPath $Files).ProviderPath)
$OutputPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputPath)
if ([IO.Path]::GetExtension($OutputPath) -ine '.msi') { throw 'OutputPath must end in .msi.' }
$root = Split-Path -Parent $PSScriptRoot
$payload = [ordered]@{ Sidestep = 'Sidestep.exe'; InstalledMarker = 'Sidestep.installed' }
$entries = @{}
foreach ($item in (Get-ChildItem -LiteralPath $Files -Force)) {
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $item.Name -cnotin $payload.Values -or $item.Length -le 0 -or $item.Length -gt 64MB) {
        throw "Unexpected or invalid installation file $($item.Name)."
    }
    $entries.Add($item.Name,$item)
}
foreach ($name in $payload.Values) {
    if (!$entries.ContainsKey($name)) { throw "Missing installation file $name." }
}
$marker = $entries[$payload.InstalledMarker]
if (![Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($marker.FullName)).Equals('Sidestep installed')) {
    throw 'Sidestep.installed must match the marker written by Setup.'
}
$exe = $entries[$payload.Sidestep]
$metadata = [Diagnostics.FileVersionInfo]::GetVersionInfo($exe.FullName)
$exeVersion = [version]$metadata.FileVersion
$version = $exeVersion.ToString(3)
$expectedProduct = if ($exeVersion.Revision -gt 0) { $exeVersion.ToString(4) } else { $version }
if ($metadata.OriginalFilename -cne 'Sidestep-Portable-win-x64.exe' -or $expectedProduct -cne $metadata.ProductVersion -or
    $exeVersion.Major -gt 255 -or $exeVersion.Minor -gt 255 -or $exeVersion.Build -gt 65535) {
    throw 'Expected the portable release renamed to Sidestep.exe with a valid Windows Installer version.'
}
$upgradeCode = '{881BD938-EEF5-4335-9EF9-F9C2526641CB}'
$productCode = [guid]::NewGuid().ToString('B').ToUpperInvariant()

# PowerShell 7 needs explicit dispatch for some Windows Installer COM members.
function Invoke-SidestepMsi($Object, [string]$Name, [object[]]$Arguments = @(), $Mode = 'InvokeMethod') {
    $Object.GetType().InvokeMember($Name,$Mode,$null,$Object,$Arguments)
}
function Close-SidestepMsi($Object) {
    if ($null -ne $Object) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($Object) }
}

# An IDT file describes column names, types, keys, and tab-separated rows.
# Spell the rows with ^ here so Windows Installer's | separator stays literal.
function Add-SidestepTable([string]$Name, [string]$Schema, [string[]]$Rows, [string]$Keys = '') {
    $names = @()
    $types = @()
    foreach ($column in $Schema.Split(' ')) {
        $field,$type = $column.Split(':')
        $names += $field
        $types += $type
    }
    if (!$Keys) { $Keys = $names[0] }
    $lines = @(($names -join "`t"), ($types -join "`t"), ("$Name`t" + $Keys.Replace(' ', "`t")))
    foreach ($row in ($Rows -split '\r?\n')) {
        if (!$row) { continue }
        if ($row.Split('^').Count -ne $names.Count) { throw "Invalid $Name row $row" }
        $lines += $row.Replace('^',"`t")
    }
    [IO.File]::WriteAllLines((Join-Path $stage "$Name.idt"), $lines, [Text.Encoding]::ASCII)
    Invoke-SidestepMsi $db Import @($stage,"$Name.idt")
}

function Add-SidestepIcon {
    Add-SidestepTable Icon 'Name:s72 Data:v0' ''
    $view = Invoke-SidestepMsi $db OpenView @('INSERT INTO `Icon` (`Name`, `Data`) VALUES (?, ?)')
    $record = Invoke-SidestepMsi $installer CreateRecord 2
    try {
        Invoke-SidestepMsi $record StringData @(1,'Pip.ico') SetProperty
        Invoke-SidestepMsi $record SetStream @(2,[string](Join-Path $root 'assets\pip\Pip.ico'))
        Invoke-SidestepMsi $view Execute @($record)
    } finally {
        Invoke-SidestepMsi $view Close
        Close-SidestepMsi $record
        Close-SidestepMsi $view
    }
}

function New-SidestepDatabase {
    # Word Count 8 selects long source names, loose files and no elevation.
    $summary = @{
        1=1252; 2='Installation Database'; 3='Sidestep'; 4='Sidestep contributors'; 5='Installer'
        6='Installs Sidestep for the current Windows user.'; 7='x64;1033'
        9=[guid]::NewGuid().ToString('B').ToUpperInvariant(); 14=500; 15=8; 18='Sidestep setup'; 19=2
    }
    $info = Invoke-SidestepMsi $db SummaryInformation 20 GetProperty
    try {
        foreach ($item in $summary.GetEnumerator()) {
            Invoke-SidestepMsi $info Property @([int]$item.Key,$item.Value) SetProperty
        }
        Invoke-SidestepMsi $info Persist
    } finally { Close-SidestepMsi $info }

    # MSI ProductVersion accepts only three numeric fields. The inclusive
    # VersionMax deliberately lets a four-field hotfix replace an earlier
    # release with the same MSI version. Each package gets its own ProductCode.
    Add-SidestepTable Property 'Property:s72 Value:l0' @"
ProductName^Sidestep
ProductCode^$productCode
ProductVersion^$version
ProductLanguage^1033
UpgradeCode^$upgradeCode
Manufacturer^Sidestep contributors
ARPNOMODIFY^1
ARPNOREPAIR^1
ARPPRODUCTICON^Pip.ico
ARPURLINFOABOUT^https://github.com/knife8435/sidestep
ARPHELPLINK^https://github.com/knife8435/sidestep/issues
SecureCustomProperties^PREVIOUS;NEWER;DESKTOPSHORTCUT
"@
    Add-SidestepTable Upgrade 'UpgradeCode:s38 VersionMin:S20 VersionMax:S20 Language:S255 Attributes:i4 Remove:S255 ActionProperty:s72' @(
        "$upgradeCode^^$version^^513^^PREVIOUS"
        "$upgradeCode^$version^^^2^^NEWER"
    ) 'UpgradeCode VersionMin VersionMax Language Attributes'
    Add-SidestepTable LaunchCondition 'Condition:s255 Description:l255' @'
Installed OR NOT NEWER^A newer version of Sidestep is already installed.
Installed OR NOT ALLUSERS^Sidestep installs for the current Windows user only.
'@
    # The source portion after each colon is "." up to INSTALLFOLDER. This
    # keeps Sidestep.exe and Sidestep.installed beside the MSI.
    Add-SidestepTable Directory 'Directory:s72 Directory_Parent:S72 DefaultDir:l255' @'
TARGETDIR^^SourceDir
LocalAppDataFolder^TARGETDIR^.
ProgramsDir^LocalAppDataFolder^Programs:.
INSTALLFOLDER^ProgramsDir^SIDEST~1|Sidestep-Rust:.
ProgramMenuFolder^TARGETDIR^.
SidestepMenu^ProgramMenuFolder^Sidestep
DesktopFolder^TARGETDIR^.
'@
    Add-SidestepTable Feature 'Feature:s38 Feature_Parent:S38 Title:L64 Description:L255 Display:I2 Level:i2 Directory_:S72 Attributes:i2' 'Main^^Sidestep^Sidestep desktop pet^1^1^INSTALLFOLDER^24'
    # These component IDs persist across Rust upgrades. Every component has an
    # HKCU key path under an installer-specific key outside the user's profile.
    Add-SidestepTable Component 'Component:s72 ComponentId:S38 Directory_:s72 Attributes:i2 Condition:S255 KeyPath:S72' $components
    Add-SidestepTable FeatureComponents 'Feature_:s38 Component_:s72' ($componentNames | ForEach-Object { "Main^$_" }) 'Feature_ Component_'
    Add-SidestepTable Registry 'Registry:s72 Root:i2 Key:l255 Name:L255 Value:L0 Component_:s72' ($componentNames | ForEach-Object {
        "Reg$_^1^Software\Sidestep-Rust\Installer^$_^[ProductVersion]^$_"
    })
    Add-SidestepTable Shortcut 'Shortcut:s72 Directory_:s72 Name:l128 Component_:s72 Target:s72 Arguments:S255 Description:L255 Hotkey:I2 Icon_:S72 IconIndex:I2 ShowCmd:I2 WkDir:S72 DisplayResourceDLL:S255 DisplayResourceId:I2 DescriptionResourceDLL:S255 DescriptionResourceId:I2' @'
Start^SidestepMenu^Sidestep^StartLink^[#Sidestep]^^Sidestep desktop pet^^^^1^INSTALLFOLDER^^^^
Desktop^DesktopFolder^Sidestep^DeskLink^[#Sidestep]^^Sidestep desktop pet^^^^1^INSTALLFOLDER^^^^
'@
    # Empty directories only. File removal is limited to MSI-owned payloads.
    Add-SidestepTable RemoveFile 'FileKey:s72 Component_:s72 FileName:L255 DirProperty:s72 InstallMode:i2' @'
App^App^^INSTALLFOLDER^2
StartMenu^StartLink^^SidestepMenu^2
'@
    Add-SidestepIcon

    # The App component always installs and removes the two files together.
    $fileRows = @(
        "Sidestep^App^Sidestep.exe^$($exe.Length)^$exeVersion^^512^1"
        "InstalledMarker^App^SIDESTEP.INS|Sidestep.installed^$($marker.Length)^^^512^2"
    )
    $hash = Invoke-SidestepMsi $installer FileHash @([string]$marker.FullName,0)
    try {
        $parts = foreach ($i in 1..4) { Invoke-SidestepMsi $hash IntegerData @([int]$i) GetProperty }
        $hashRow = 'InstalledMarker^0^' + ($parts -join '^')
    } finally { Close-SidestepMsi $hash }
    Add-SidestepTable File 'File:s72 Component_:s72 FileName:l255 FileSize:i4 Version:S72 Language:S20 Attributes:I2 Sequence:i4' $fileRows
    Add-SidestepTable MsiFileHash 'File_:s72 Options:i2 HashPart1:i4 HashPart2:i4 HashPart3:i4 HashPart4:i4' $hashRow
    Add-SidestepTable Media 'DiskId:i2 LastSequence:i4 DiskPrompt:L64 Cabinet:S255 VolumeLabel:S32 Source:S72' "1^$($payload.Count)^^^^"

    # Type 18 runs the installed EXE, 1024 defers it to the user's transaction
    # and 64 makes a missing or locked shortcut nonfatal on uninstall.
    Add-SidestepTable CustomAction 'Action:s72 Type:i2 Source:S72 Target:S255' @'
RemoveStartupLink^1106^Sidestep^--remove-startup
'@

    # The bootstrapper gathers consent and the shortcut choice. Windows
    # Installer handles transactional replacement, rollback and uninstall.
    $sequence = 'Action:s72 Condition:S255 Sequence:I2'
    $prepare = @('FindRelatedProducts^^25','LaunchConditions^^100','ValidateProductID^^700',
        'CostInitialize^^800','FileCost^^900','CostFinalize^^1000')
    Add-SidestepTable InstallUISequence $sequence ($prepare + 'ExecuteAction^^1300')
    Add-SidestepTable InstallExecuteSequence $sequence ($prepare + @(
        'InstallValidate^^1400','InstallInitialize^^1500','RemoveExistingProducts^^1501',
        'ProcessComponents^^1600','UnpublishFeatures^^1800','RemoveRegistryValues^^2600',
        'RemoveShortcuts^^3200',
        'RemoveStartupLink^Installed AND REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE^3300',
        'RemoveFiles^^3500','RemoveFolders^^3600',
        'InstallFiles^^4000','CreateShortcuts^^4500','WriteRegistryValues^^5000',
        'RegisterUser^^6000','RegisterProduct^^6100','PublishFeatures^^6300','PublishProduct^^6400',
        'InstallFinalize^^6600'
    ))
    Invoke-SidestepMsi $db Commit
}

$components = @(
    'App^{87F1FD83-3944-4CED-B679-0C47DFEA910E}^INSTALLFOLDER^260^^RegApp'
    'StartLink^{76B5F707-0AEF-4349-A5D2-D9D1284BDA5C}^SidestepMenu^260^^RegStartLink'
    'DeskLink^{A57DDAA8-6C8F-471E-B924-BBFF700A2FAC}^DesktopFolder^260^DESKTOPSHORTCUT = "1"^RegDeskLink'
)
$componentNames = foreach ($component in $components) { $component.Split('^')[0] }
$parent = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($OutputPath)).FullName
$name = 'msi-' + [guid]::NewGuid().ToString('N')
$stage = [IO.Directory]::CreateDirectory((Join-Path $parent $name)).FullName
$pending = Join-Path $stage 'Sidestep.msi'
try {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    try {
        $db = Invoke-SidestepMsi $installer OpenDatabase @([string]$pending,3)
        try { New-SidestepDatabase } finally { Close-SidestepMsi $db }
        if ($Verify) { . (Join-Path $PSScriptRoot 'test-msi.ps1') }
    } finally { Close-SidestepMsi $installer }
    [IO.File]::Move($pending,$OutputPath,$true)
    Write-Output "Created Sidestep $version web setup database at $OutputPath"
} finally {
    $resolved = (Resolve-Path -LiteralPath $stage).ProviderPath
    if ([IO.Path]::GetDirectoryName($resolved) -eq $parent -and [IO.Path]::GetFileName($resolved) -eq $name -and
        !([IO.File]::GetAttributes($resolved) -band [IO.FileAttributes]::ReparsePoint)) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
