#Requires -Version 7.0
# Verify the complete local release. No live download or installation.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Artifacts)
$ErrorActionPreference = 'Stop'
$dir = (Resolve-Path -LiteralPath $Artifacts).ProviderPath
$setup = Join-Path $dir 'Sidestep-Setup-win-x64.exe'
$zip = Join-Path $dir 'Sidestep-Portable-win-x64.zip'
$names = 'Sidestep-Portable-win-x64.exe','Sidestep-Setup-win-x64.exe','Sidestep-Portable-win-x64.zip'
$lines = @(Get-Content -LiteralPath (Join-Path $dir 'SHA256SUMS.txt'))
if ($lines.Count -ne $names.Count) { throw 'Unexpected SHA256SUMS.txt length.' }
foreach ($name in $names) {
    $digest = (Get-FileHash -LiteralPath (Join-Path $dir $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($lines -cnotcontains "$digest  $name") { throw "Missing or incorrect checksum for $name." }
}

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

Test-SidestepPackage $zip 0
$probe = Join-Path ([IO.Path]::GetTempPath()) ("Sidestep test " + [guid]::NewGuid().ToString('N') + '.zip')
$bytes = [IO.File]::ReadAllBytes($zip)
$offset = [int]($bytes.Length / 2)
$bytes[$offset] = $bytes[$offset] -bxor 1
$stream = [IO.File]::Open($probe, [IO.FileMode]::CreateNew)
try {
    try { $stream.Write($bytes,0,$bytes.Length) } finally { $stream.Dispose() }
    Test-SidestepPackage $probe 1
    [IO.File]::WriteAllBytes($probe, [byte[]](1,2,3))
    Test-SidestepPackage $probe 1
} finally { [IO.File]::Delete($probe) }
Test-SidestepPackage $probe 1
Write-Output 'Verified all three SHA-256 entries. Setup accepted the release ZIP and rejected changed, truncated and missing files.'
