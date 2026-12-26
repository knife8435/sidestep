#Requires -Version 7.0
# Author the small per-user MSI bundled into Sidestep's web installer.
# Files must be the reviewed release ZIP extracted without Sidestep.portable.
# The bootstrapper places this database directly beside the extracted EXE.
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
$exe = Join-Path $Files 'Sidestep.exe'
$metadata = [Diagnostics.FileVersionInfo]::GetVersionInfo($exe)
$exeVersion = [version]$metadata.FileVersion
$version = $exeVersion.ToString(3)
if ($metadata.OriginalFilename -cne 'Sidestep.exe' -or $version -cne $metadata.ProductVersion -or
    $exeVersion.Major -gt 255 -or $exeVersion.Minor -gt 255 -or $exeVersion.Build -gt 65535) {
    throw 'Expected Sidestep.exe with a valid three-part Windows Installer version.'
}
$upgradeCode = '{881BD938-EEF5-4335-9EF9-F9C2526641CB}'
$productCode = [guid]::NewGuid().ToString('B').ToUpperInvariant()

# Constrain the installed tree to the release payload, never a portable profile.
# The Rust toolchain may omit its standard library HTML notice.
$required = @(
    'Sidestep.exe','LICENSE','LibWebP-LICENSE.txt','THIRD-PARTY-NOTICES.txt','README.md','CHANGELOG.md',
    'docs\USAGE.md','docs\PETS.md','docs\BUILDING.md','docs\RELEASING.md',
    'docs\images\pet.png','docs\images\agents.png','assets\branding\logo.png','assets\branding\social-preview.png',
    'adapters\README.md','adapters\notify.cjs','adapters\notify.sh','adapters\mcp.cjs','adapters\tests.cjs',
    'adapters\codex\hooks.json','adapters\claude\settings.json'
)
$allowed = $required + 'Rust-stdlib-notices.html'
$directories = @{
    ''='App'; 'assets'='Assets'; 'assets\branding'='Branding'; 'docs'='Docs'; 'docs\images'='Images'
    'adapters'='Adapters'; 'adapters\claude'='Claude'; 'adapters\codex'='Codex'
}
$entries = [ordered]@{}
foreach ($item in (Get-ChildItem -LiteralPath $Files -Force -Recurse | Sort-Object FullName)) {
    $relative = [IO.Path]::GetRelativePath($Files, $item.FullName)
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Unexpected link $relative." }
    if ($item.PSIsContainer) {
        if (!$directories.ContainsKey($relative)) { throw "Unexpected directory $relative." }
    } elseif ($relative -cin $allowed -and $item.Length -gt 0 -and $item.Length -le 64MB) {
        $entries.Add($relative,$item)
    } else { throw "Unexpected or invalid release file $relative." }
}
foreach ($name in $required) {
    if (!$entries.Contains($name)) { throw "Missing release file $name." }
}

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

    # Each build has its own product code. Only this Rust upgrade family can be
    # replaced. A cached MSI remains sufficient for removal without the ZIP.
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
    # keeps Sidestep.exe beside the MSI and preserves the ZIP's subdirectories.
    Add-SidestepTable Directory 'Directory:s72 Directory_Parent:S72 DefaultDir:l255' @'
TARGETDIR^^SourceDir
LocalAppDataFolder^TARGETDIR^.
ProgramsDir^LocalAppDataFolder^Programs:.
INSTALLFOLDER^ProgramsDir^SIDEST~1|Sidestep-Rust:.
Adapters^INSTALLFOLDER^adapters
Codex^Adapters^codex
Claude^Adapters^claude
Docs^INSTALLFOLDER^docs
Images^Docs^images
Assets^INSTALLFOLDER^assets
Branding^Assets^branding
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
Branding^Branding^^Branding^2
Assets^Branding^^Assets^2
Images^Images^^Images^2
Docs^Docs^^Docs^2
Codex^Codex^^Codex^2
Claude^Claude^^Claude^2
Adapters^Adapters^^Adapters^2
App^App^^INSTALLFOLDER^2
StartMenu^StartLink^^SidestepMenu^2
'@
    Add-SidestepIcon

    $fileRows = @()
    $hashRows = @()
    foreach ($relative in $entries.Keys) {
        $file = $entries[$relative]
        $component = $directories[[IO.Path]::GetDirectoryName($relative)]
        $id = $component + '_' + $file.Name.Replace('-','_')
        $index = $payload.Count + 1
        $name = $file.Name
        if ($name -notmatch '^[A-Za-z0-9_-]{1,8}(\.[A-Za-z0-9]{1,3})?$') { $name = "FILE$index.BIN|$name" }
        $fileVersion = ''
        if ($relative -eq 'Sidestep.exe') {
            $id = 'Sidestep'
            $fileVersion = $exeVersion.ToString()
        } else {
            $hash = Invoke-SidestepMsi $installer FileHash @([string]$file.FullName,0)
            try {
                $parts = foreach ($i in 1..4) { Invoke-SidestepMsi $hash IntegerData @([int]$i) GetProperty }
                $hashRows += "$id^0^" + ($parts -join '^')
            } finally { Close-SidestepMsi $hash }
        }
        $payload.Add($id,$relative)
        $fileRows += "$id^$component^$name^$($file.Length)^$fileVersion^^512^$index"
    }
    Add-SidestepTable File 'File:s72 Component_:s72 FileName:l255 FileSize:i4 Version:S72 Language:S20 Attributes:I2 Sequence:i4' $fileRows
    Add-SidestepTable MsiFileHash 'File_:s72 Options:i2 HashPart1:i4 HashPart2:i4 HashPart3:i4 HashPart4:i4' $hashRows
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
    'Adapters^{9F1D9F0A-1F7B-4D9F-829E-BC1E43D0905C}^Adapters^260^^RegAdapters'
    'Codex^{2D35EED5-6B1D-4C8A-B547-B902FE458E15}^Codex^260^^RegCodex'
    'Claude^{53429551-77FD-4A5D-8FB5-522E8321F3A2}^Claude^260^^RegClaude'
    'Docs^{B9DF2530-6CC2-4DED-B861-9A58C3D7A3F8}^Docs^260^^RegDocs'
    'Images^{8352671B-0C79-448F-AB1C-C01DBC605166}^Images^260^^RegImages'
    'Branding^{6A78C4F5-1819-4A5A-9892-21C2D50A3A7B}^Branding^260^^RegBranding'
    'StartLink^{76B5F707-0AEF-4349-A5D2-D9D1284BDA5C}^SidestepMenu^260^^RegStartLink'
    'DeskLink^{A57DDAA8-6C8F-471E-B924-BBFF700A2FAC}^DesktopFolder^260^DESKTOPSHORTCUT = "1"^RegDeskLink'
)
$componentNames = foreach ($component in $components) { $component.Split('^')[0] }
$payload = [ordered]@{}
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
