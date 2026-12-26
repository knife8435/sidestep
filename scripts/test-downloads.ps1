#Requires -Version 7.0
# Verify the complete local release. No live download or installation.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Artifacts)
$ErrorActionPreference = 'Stop'
$dir = (Resolve-Path -LiteralPath $Artifacts).ProviderPath
$setup = Join-Path $dir 'Sidestep-Setup-win-x64.exe'
$portable = Join-Path $dir 'Sidestep-Portable-win-x64.exe'
$versions = foreach ($path in $setup,$portable) {
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($path)
    if ($info.OriginalFilename -cne [IO.Path]::GetFileName($path) -or
        $info.ProductName -cne 'Sidestep' -or $info.ProductVersion -notmatch '^\d+\.\d+\.\d+(\.\d+)?$' -or
        $info.FileVersion -notin @($info.ProductVersion, "$($info.ProductVersion).0")) {
        throw "Unexpected Windows release metadata for $path."
    }
    $info.ProductVersion
}
if ($versions[0] -cne $versions[1]) { throw 'Mismatched Setup and portable EXE versions.' }

function Test-SidestepPackage([string]$Path, [int]$Expected) {
    $start = [Diagnostics.ProcessStartInfo]::new($setup)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
    $start.ArgumentList.Add('--verify-package')
    $start.ArgumentList.Add($Path)
    $process = [Diagnostics.Process]::Start($start)
    try {
        if (!$process.WaitForExit(30000)) {
            $process.Kill()
            throw 'Setup package verification timed out.'
        }
        if ($process.ExitCode -ne $Expected) {
            throw "Expected verification status $Expected for $Path, got $($process.ExitCode)."
        }
    } finally { $process.Dispose() }
}

Test-SidestepPackage $portable 0
$probe = Join-Path ([IO.Path]::GetTempPath()) ("Sidestep test " + [guid]::NewGuid().ToString('N') + '.bin')
$bytes = [IO.File]::ReadAllBytes($portable)
$offset = [int]($bytes.Length / 2)
$bytes[$offset] = $bytes[$offset] -bxor 1
$stream = [IO.File]::Open($probe, [IO.FileMode]::CreateNew)
try {
    try { $stream.Write($bytes,0,$bytes.Length) } finally { $stream.Dispose() }
    Test-SidestepPackage $probe 1
    [IO.File]::WriteAllBytes($probe, [byte[]](0x50,0x4b,3,4))
    Test-SidestepPackage $probe 1
    [IO.File]::WriteAllBytes($probe, [byte[]](1,2,3))
    Test-SidestepPackage $probe 1
} finally { [IO.File]::Delete($probe) }
Test-SidestepPackage $probe 1
Write-Output 'Setup accepted the exact portable EXE and rejected changed, invalid, truncated and missing files.'
