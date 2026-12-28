#Requires -Version 7.0
# Exercise signing logic with an in-process stand-in. No certificate store,
# network, SignTool executable, or artifact writes are used.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'sign-windows.ps1')

function Assert-SidestepSigningFailure([scriptblock]$Operation, [string]$Expected) {
    try { & $Operation } catch {
        if ($_.Exception.Message -notlike "*$Expected*") { throw }
        return
    }
    throw "Expected signing failure containing '$Expected'."
}

$previous = @{}
foreach ($name in 'SIDESTEP_SIGN_WINDOWS','SIDESTEP_SIGN_THUMBPRINT','SIDESTEP_SIGN_TIMESTAMP','SIDESTEP_SIGN_TOOL') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name)
}
try {
    $env:SIDESTEP_SIGN_WINDOWS = $null
    $env:SIDESTEP_SIGN_THUMBPRINT = 'partial configuration'
    if (Get-SidestepSigning) { throw 'Signing must be disabled by default.' }
    Protect-SidestepArtifact $null 'ignored.exe'
    $env:SIDESTEP_SIGN_WINDOWS = 'true'
    Assert-SidestepSigningFailure { Get-SidestepSigning } 'Set SIDESTEP_SIGN_WINDOWS to 1'
    $env:SIDESTEP_SIGN_WINDOWS = '1'
    Assert-SidestepSigningFailure { Get-SidestepSigning } 'certificate thumbprint'
    $env:SIDESTEP_SIGN_THUMBPRINT = '0' * 40
    $env:SIDESTEP_SIGN_TIMESTAMP = 'http://127.0.0.1/'
    Assert-SidestepSigningFailure { Get-SidestepSigning } 'HTTPS RFC 3161'
    $env:SIDESTEP_SIGN_TIMESTAMP = 'https://example.invalid/timestamp'
    $env:SIDESTEP_SIGN_TOOL = 'signtool.exe'
    Assert-SidestepSigningFailure { Get-SidestepSigning } 'full executable path'
    # Validate argument vectors and nonzero exit handling without executing a
    # separate command. The mock returns exit codes individually at each stage.
    $calls = [Collections.Generic.List[string[]]]::new()
    $codes = [Collections.Generic.Queue[int]]::new()
    $signing = [pscustomobject]@{
        Thumbprint = $env:SIDESTEP_SIGN_THUMBPRINT
        Timestamp = $env:SIDESTEP_SIGN_TIMESTAMP
        Tool = {
            $calls.Add([string[]]$args)
            Set-Variable -Scope 1 -Name LASTEXITCODE -Value ($codes.Dequeue())
        }
    }
    $exe = 'C:\Space in path\Sidestep.exe'
    $codes.Enqueue(0)
    $codes.Enqueue(0)
    Protect-SidestepArtifact $signing $exe
    $expectedSign = 'sign','/s','My','/sha1',$signing.Thumbprint,'/fd','SHA256','/tr',$signing.Timestamp,'/td','SHA256',$exe
    $expectedVerify = 'verify','/pa','/all','/tw',$exe
    if ($calls.Count -ne 2 -or (Compare-Object $expectedSign $calls[0] -SyncWindow 0) -or
        (Compare-Object $expectedVerify $calls[1] -SyncWindow 0)) {
        throw 'Unexpected sign and verify command arguments.'
    }
    $calls.Clear()
    $codes.Enqueue(2)
    Assert-SidestepSigningFailure { Protect-SidestepArtifact $signing $exe } 'Could not sign and timestamp'
    if ($calls.Count -ne 1) { throw 'The verifier ran after a signing warning.' }
    $calls.Clear()
    $codes.Enqueue(0)
    $codes.Enqueue(2)
    Assert-SidestepSigningFailure { Protect-SidestepArtifact $signing $exe } 'Could not verify the Authenticode'
    if ($calls.Count -ne 2) { throw 'A successful sign must be followed by verification.' }

    # Check the package recipe too. The signed portable bytes must be copied
    # and pinned before MSI creation. A signed MSI must be embedded before the
    # Setup signature. All signatures precede output hashes and verification.
    $package = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'package.ps1') -Raw
    $previousIndex = -1
    foreach ($step in @(
        'Build-SidestepBinary $binary $portableName',
        'Protect-SidestepArtifact $signing $exe',
        "[IO.File]::Copy(`$exe,(Join-Path `$source 'Sidestep.exe'))",
        'sha256 = (Get-FileHash -LiteralPath $exe',
        "'setup-msi.ps1') -Files",
        'Protect-SidestepArtifact $signing $msi',
        '$env:SIDESTEP_WEB_PAYLOAD = $stage',
        "Build-SidestepBinary 'SidestepSetup'",
        'Protect-SidestepArtifact $signing (Join-Path $stage $setupName)',
        '$sums = foreach',
        "'test-downloads.ps1') -Artifacts",
        '[IO.File]::Move((Join-Path $stage $name)'
    )) {
        $index = $package.IndexOf($step, [StringComparison]::Ordinal)
        if ($index -le $previousIndex) { throw "Missing or out of order package step '$step'." }
        $previousIndex = $index
    }
    Write-Output 'Verified unsigned opt-out, signing validation, timestamp arguments, fail-closed behavior and packaging order.'
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name]) }
}
