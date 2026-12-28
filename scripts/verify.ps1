#Requires -Version 7.0
# Verify the checkout on a Windows desktop. This never publishes a release.
[CmdletBinding()]
param([string]$Artifacts)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$server = [Diagnostics.ProcessStartInfo]::new((Get-Command node.exe).Source)
$server.UseShellExecute = $false
$server.CreateNoWindow = $true
$server.RedirectStandardOutput = $true
$server.ArgumentList.Add((Join-Path $root 'updates\mock.cjs'))
$server.ArgumentList.Add('--port')
$server.ArgumentList.Add('0')
if ($Artifacts) {
    & (Join-Path $PSScriptRoot 'test-downloads.ps1') -Artifacts $Artifacts
    $server.ArgumentList.Add('--artifacts')
    $server.ArgumentList.Add((Resolve-Path -LiteralPath $Artifacts).Path)
}
$previous = $env:SIDESTEP_TEST_UPDATE_URL
$mock = $null
Push-Location -LiteralPath $root
try {
    & cargo fmt --all -- --check
    if ($LASTEXITCODE) { throw 'Please run cargo fmt.' }
    & cargo clippy --locked --release --all-targets -- -D warnings
    if ($LASTEXITCODE) { throw 'Clippy failed.' }
    & cargo clippy --locked --release --all-targets --all-features -- -D warnings
    if ($LASTEXITCODE) { throw 'Clippy failed for the single EXE or setup.' }
    & node --test adapters/tests.cjs
    if ($LASTEXITCODE) { throw 'Adapter tests failed.' }
    & (Join-Path $PSScriptRoot 'test-signing.ps1')
    $env:SIDESTEP_TEST_UPDATE_URL = $null
    & cargo test --locked --release --features web-setup --bin SidestepSetup -- --test-threads=1
    if ($LASTEXITCODE) { throw 'Setup tests failed.' }
    & cargo test --locked --release --features standalone --bin Sidestep -- --test-threads=1 config:: hooks:: startup
    if ($LASTEXITCODE) { throw 'Standalone settings or connection tests failed.' }
    $mock = [Diagnostics.Process]::Start($server)
    $line = $mock.StandardOutput.ReadLineAsync()
    if (!$line.Wait(10000) -or $line.Result -notmatch '^http://127\.0\.0\.1:[0-9]+/manifest\.json$') {
        throw 'The loopback test server did not start.'
    }
    $env:SIDESTEP_TEST_UPDATE_URL = $line.Result
    & cargo test --locked --release -- --test-threads=1
    if ($LASTEXITCODE) { throw 'Rust tests failed.' }
    $stats = Invoke-RestMethod -Uri $line.Result.Replace('manifest.json','stats') -NoProxy -TimeoutSec 5
    # Both the engine and the live app do one startup check and one
    # explicit recheck. Restoring a cached offer must issue no requests.
    if ($stats.'/manifest.json' -ne 4 -or $stats.'/current.json' -ne 1 -or
        $stats.'/Sidestep-Portable-win-x64.exe' -ne 3 -or $stats.'/bad-hash.json' -ne 1) {
        throw "Unexpected update requests. $($stats | ConvertTo-Json -Compress)"
    }
    Write-Output 'Verified the local update check, download, opt-out, cache, checksum rejection and offline behavior.'
} finally {
    $env:SIDESTEP_TEST_UPDATE_URL = $previous
    if ($mock) {
        if (!$mock.HasExited) { $mock.Kill(); [void]$mock.WaitForExit(3000) }
        $mock.Dispose()
    }
    Pop-Location
}
