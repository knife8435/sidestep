#Requires -Version 7.0
# Build the portable EXE and version-pinned web setup. No publishing or installation.
[CmdletBinding()]
param(
    [switch]$Verify,
    [string]$OutputDirectory = (Join-Path $PSScriptRoot '..\dist')
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$platform = 'x86_64-pc-windows-msvc'
$binary = 'Sidestep'
$portableName = 'Sidestep-Portable-win-x64.exe'
$setupName = 'Sidestep-Setup-win-x64.exe'
. (Join-Path $PSScriptRoot 'sign-windows.ps1')
$signing = Get-SidestepSigning

# Read the notices from the actual locked dependency sources, including any
# extra Unicode or NOTICE files. Stop if a new license needs manual review.
function Get-SidestepNotices($Packages, [string]$Sysroot) {
    $text = [Text.StringBuilder]::new()
    [void]$text.AppendLine('Sidestep for Windows | Third-party notices')
    [void]$text.AppendLine('The embedded libwebp 1.6.0 and libsharpyuv notice appears above.')
    [void]$text.AppendLine()
    [void]$text.AppendLine("Rust standard library | $(rustc --version)")
    [void]$text.AppendLine('https://github.com/rust-lang/rust/tree/master/library')
    $credit = 'The Rust Project Developers (see https://thanks.rust-lang.org)'
    $mit = Join-Path $Sysroot 'share\doc\rust\licenses\MIT.txt'
    if ([IO.File]::Exists($mit)) {
        [void]$text.AppendLine([IO.File]::ReadAllText($mit).Replace('<year> <copyright holders>', $credit))
    } else {
        [void]$text.AppendLine($credit)
        [void]$text.AppendLine('https://github.com/rust-lang/rust/blob/master/LICENSE-MIT')
    }
    foreach ($crate in ($Packages | Where-Object source | Sort-Object name,version)) {
        $files = Get-ChildItem -LiteralPath (Split-Path -Parent $crate.manifest_path) -File
        $license = $files | Where-Object Name -eq 'LICENSE-MIT' | Select-Object -First 1
        if (!$license) { $license = $files | Where-Object Name -eq 'LICENSE' | Select-Object -First 1 }
        if (!$license -or $crate.license -notmatch '\bMIT\b|^Zlib$') {
            throw "Review the license files for $($crate.name) $($crate.version)."
        }
        [void]$text.AppendLine()
        [void]$text.AppendLine("=== $($crate.name) $($crate.version) | $($crate.license) ===")
        [void]$text.AppendLine($crate.repository)
        [void]$text.AppendLine([IO.File]::ReadAllText($license.FullName))
        foreach ($extra in ($files | Where-Object Name -Match '^(LICENSE-UNICODE|NOTICE(\.txt)?)$')) {
            [void]$text.AppendLine([IO.File]::ReadAllText($extra.FullName))
        }
    }
    return $text.ToString()
}

# file!() and panic locations can include the packager's profile and Cargo
# cache. Apply the mapping to dependency builds as well as the final crate.
function Get-SidestepReleaseFlags($Prefixes) {
    # Preserve Cargo's environment flag precedence. The unit separator keeps
    # each remap argument intact when directories contain spaces.
    $separator = [char]31
    $flags = @()
    if ($env:CARGO_ENCODED_RUSTFLAGS) {
        $flags += $env:CARGO_ENCODED_RUSTFLAGS.Split($separator)
    } else {
        foreach ($existing in $env:RUSTFLAGS, $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS, $env:CARGO_BUILD_RUSTFLAGS) {
            if ($existing) {
                $flags += $existing.Split(' ', [StringSplitOptions]::RemoveEmptyEntries)
                break
            }
        }
    }
    # rustc uses the last matching prefix, so specific mappings go last.
    foreach ($path in ($Prefixes.Keys | Sort-Object Length, { $_ })) {
        $flags += "--remap-path-prefix=$path=$($Prefixes[$path])"
        $flags += "--remap-path-prefix=$($path.Replace('\','/'))=$($Prefixes[$path])"
    }
    return $flags -join $separator
}

function Build-SidestepBinary([string]$Target, [string]$Filename, [string]$Feature = '') {
    $options = @('rustc','--locked','--release','--bin',$Target,'--message-format=json-render-diagnostics')
    if ($Feature) { $options += @('--features',$Feature) }
    $messages = & cargo @options -- -C target-feature=+crt-static
    if ($LASTEXITCODE) { throw "Could not compile $Filename." }
    $artifacts = @(foreach ($message in $messages) {
        $item = $message | ConvertFrom-Json
        if ($item.reason -eq 'compiler-artifact' -and $item.package_id -eq $package.id -and
            $item.target.name -ceq $Target -and $item.executable) { $item.executable }
    })
    if ($artifacts.Count -ne 1) { throw "Expected one $Target.exe from Cargo." }
    $exe = $artifacts[0]
    # Linker and generated-code paths are outside rustc's remapping. Refuse
    # to package the executable if any known source root remains visible.
    $bytes = [IO.File]::ReadAllBytes($exe)
    foreach ($image in [Text.Encoding]::UTF8.GetString($bytes),
                       [Text.Encoding]::Unicode.GetString($bytes),
                       [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)) {
        foreach ($path in $prefixes.Keys) {
            foreach ($needle in $path,$path.Replace('\','/')) {
                if ($image.Contains($needle, [StringComparison]::OrdinalIgnoreCase)) {
                    throw "An absolute build path remains in $Filename. Check your release flags."
                }
            }
        }
    }
    $version = [Diagnostics.FileVersionInfo]::GetVersionInfo($exe)
    if ($version.ProductVersion -cne $releaseVersion -or $version.FileVersion -cne $fileVersion -or
        $version.OriginalFilename -cne $Filename) {
        throw "The Windows executable must be $Filename version $releaseVersion."
    }
    # A Cargo configuration can override the target even on an x64 host.
    $inputFile = [IO.File]::OpenRead($exe)
    try {
        $pe = [Reflection.PortableExecutable.PEReader]::new($inputFile)
        try {
            if ($pe.PEHeaders.CoffHeader.Machine -ne [Reflection.PortableExecutable.Machine]::Amd64) {
                throw "The portable build requires a Windows x64 binary. Check your Cargo build target."
            }
        } finally { $pe.Dispose() }
    } finally { $inputFile.Dispose() }
    [IO.File]::Copy($exe,(Join-Path $stage $Filename))
}

$out = [IO.Directory]::CreateDirectory($out).FullName
$stageName = 'sidestep-' + [guid]::NewGuid().ToString('N')
$stage = [IO.Directory]::CreateDirectory((Join-Path $out $stageName)).FullName
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
$previousPin = $env:SIDESTEP_WEB_PAYLOAD
$previousNotices = $env:SIDESTEP_RELEASE_NOTICES
$previousTestFeed = $env:SIDESTEP_TEST_UPDATE_URL
Push-Location -LiteralPath $root
try {
    $compiler = & rustc -vV
    if ($LASTEXITCODE -or $compiler -notcontains "host: $platform") { throw "Use Rust for $platform." }
    $sysroot = & rustc --print sysroot
    if ($LASTEXITCODE) { throw 'Cannot locate the Rust toolchain.' }
    $metadata = & cargo metadata --locked --format-version 1 --filter-platform $platform
    if ($LASTEXITCODE) { throw 'Could not read the locked dependency graph.' }
    $meta = $metadata | ConvertFrom-Json
    $package = $meta.packages | Where-Object id -eq $meta.resolve.root
    # Mirror build.rs. Only hotfix tags have a fourth component.
    $releaseVersion = $package.version.Replace('+', '.')
    $fileVersion = if ($package.version.Contains('+')) { $releaseVersion } else { "$releaseVersion.0" }
    $prefixes = @{}
    $prefixes[$meta.workspace_root] = '/sidestep'
    $prefixes[$meta.target_directory] = '/target'
    foreach ($crate in $meta.packages) {
        if ($crate.source) {
            $crateDirectory = Split-Path -Parent $crate.manifest_path
            $prefixes[(Split-Path -Parent $crateDirectory)] = '/crates'
        }
    }
    $env:CARGO_ENCODED_RUSTFLAGS = Get-SidestepReleaseFlags $prefixes
    $env:SIDESTEP_WEB_PAYLOAD = $null
    $env:SIDESTEP_RELEASE_NOTICES = $null
    if ($Verify) {
        $env:SIDESTEP_TEST_UPDATE_URL = $null
        & (Join-Path $PSScriptRoot 'test-signing.ps1')
        & cargo test --release --locked --lib --bin Sidestep -- --test-threads=1
        if ($LASTEXITCODE) { throw 'Sidestep release tests failed.' }
        & cargo test --release --locked --features web-setup --bin SidestepSetup -- --test-threads=1
        if ($LASTEXITCODE) { throw 'Setup release tests failed.' }
    }

    $notices = Get-SidestepNotices $meta.packages $sysroot
    $embedded = @(
        [IO.File]::ReadAllText((Join-Path $root 'LICENSE'))
        [IO.File]::ReadAllText((Join-Path $root 'third_party\libwebp\LibWebP-LICENSE.txt'))
        $notices
    ) -join [Environment]::NewLine
    $env:SIDESTEP_RELEASE_NOTICES = Join-Path $stage 'notices.txt'
    [IO.File]::WriteAllText($env:SIDESTEP_RELEASE_NOTICES,$embedded)
    # A single immutable EXE serves portable users, Setup and the updater.
    # The MSI adds a local marker so the installed copy uses Local AppData.
    Build-SidestepBinary $binary $portableName 'standalone'
    $exe = Join-Path $stage $portableName
    Protect-SidestepArtifact $signing $exe
    $source = [IO.Directory]::CreateDirectory((Join-Path $stage 'files')).FullName
    [IO.File]::Copy($exe,(Join-Path $source 'Sidestep.exe'))
    [IO.File]::WriteAllText((Join-Path $source 'Sidestep.installed'), 'Sidestep installed', [Text.Encoding]::ASCII)
    $pin = [ordered]@{
        version = $releaseVersion
        bytes = [IO.FileInfo]::new($exe).Length
        sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    [IO.File]::WriteAllText((Join-Path $stage 'payload.json'), ($pin | ConvertTo-Json -Compress -Depth 4))
    $msi = Join-Path $stage 'Sidestep.msi'
    & (Join-Path $PSScriptRoot 'setup-msi.ps1') -Files $source -OutputPath $msi -Verify:$Verify
    Protect-SidestepArtifact $signing $msi
    $env:SIDESTEP_WEB_PAYLOAD = $stage
    Build-SidestepBinary 'SidestepSetup' $setupName 'web-setup'
    Protect-SidestepArtifact $signing (Join-Path $stage $setupName)

    $downloads = @($portableName,$setupName)
    $sums = foreach ($name in $downloads) {
        $digest = (Get-FileHash -LiteralPath (Join-Path $stage $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$digest  $name"
    }
    & (Join-Path $PSScriptRoot 'test-downloads.ps1') -Artifacts $stage
    foreach ($name in $downloads) {
        [IO.File]::Move((Join-Path $stage $name),(Join-Path $out $name),$true)
    }
    Write-Output "Sidestep $releaseVersion | Verified portable EXE and matching Setup | $out"
    Write-Output $sums
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    $env:SIDESTEP_WEB_PAYLOAD = $previousPin
    $env:SIDESTEP_RELEASE_NOTICES = $previousNotices
    $env:SIDESTEP_TEST_UPDATE_URL = $previousTestFeed
    Pop-Location
    $resolved = (Resolve-Path -LiteralPath $stage).ProviderPath
    if ([IO.Path]::GetDirectoryName($resolved) -eq [IO.Path]::TrimEndingDirectorySeparator($out) -and
        [IO.Path]::GetFileName($resolved) -eq $stageName -and
        !([IO.File]::GetAttributes($resolved) -band [IO.FileAttributes]::ReparsePoint)) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
