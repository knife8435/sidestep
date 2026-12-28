# Dot-source this file from the packager. Reading configuration does not sign anything.
function Get-SidestepSigning {
    $enabled = $env:SIDESTEP_SIGN_WINDOWS
    if ([string]::IsNullOrEmpty($enabled) -or $enabled -ceq '0') { return }
    if ($enabled -cne '1') { throw 'Set SIDESTEP_SIGN_WINDOWS to 1 to sign, or leave it unset.' }
    if ($env:SIDESTEP_SIGN_THUMBPRINT -notmatch '^[0-9a-fA-F]{40}$') {
        throw 'SIDESTEP_SIGN_THUMBPRINT must be the 40-digit Current User code signing certificate thumbprint.'
    }
    $timestamp = $null
    if (![Uri]::TryCreate($env:SIDESTEP_SIGN_TIMESTAMP, [UriKind]::Absolute, [ref]$timestamp) -or
        $timestamp.Scheme -ne 'https' -or !$timestamp.Host -or $timestamp.UserInfo -or $timestamp.Fragment) {
        throw 'Set SIDESTEP_SIGN_TIMESTAMP to the HTTPS RFC 3161 timestamp URL from your provider.'
    }
    $tool = $env:SIDESTEP_SIGN_TOOL
    if (!$tool) {
        $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
        if (Test-Path -LiteralPath $kits -PathType Container) {
            $tool = Get-ChildItem -LiteralPath $kits -Directory |
                Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
                Sort-Object { [version]$_.Name } -Descending |
                ForEach-Object { Join-Path $_.FullName 'x64\signtool.exe' } |
                Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
                Select-Object -First 1
        }
    }
    if (!$tool -or ![IO.Path]::IsPathFullyQualified($tool) -or
        [IO.Path]::GetExtension($tool) -ine '.exe' -or !(Test-Path -LiteralPath $tool -PathType Leaf)) {
        throw 'Install Windows SDK SignTool or set SIDESTEP_SIGN_TOOL to its full executable path.'
    }
    [pscustomobject]@{
        Tool = $tool
        Thumbprint = $env:SIDESTEP_SIGN_THUMBPRINT
        Timestamp = $timestamp.AbsoluteUri
    }
}

function Protect-SidestepArtifact($Signing, [string]$Path) {
    if (!$Signing) { return }
    $name = [IO.Path]::GetFileName($Path)
    # SHA-1 here selects the certificate by thumbprint. The file and timestamp
    # digests both use SHA-256. A SignTool warning is also a packaging failure.
    & $Signing.Tool sign /s My /sha1 $Signing.Thumbprint /fd SHA256 /tr $Signing.Timestamp /td SHA256 $Path
    if ($LASTEXITCODE -ne 0) { throw "Could not sign and timestamp $name." }
    & $Signing.Tool verify /pa /all /tw $Path
    if ($LASTEXITCODE -ne 0) { throw "Could not verify the Authenticode signature and timestamp for $name." }
}
