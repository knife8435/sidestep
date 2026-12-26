#Requires -Version 7.0
# Build the portable EXE, ZIP and version-pinned web setup. No publishing or installation.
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
$archiveName = 'Sidestep-Portable-win-x64.zip'

# Read the notices from the actual locked dependency sources, including any
# extra Unicode or NOTICE files. Stop if a new license needs manual review.
function Get-SidestepNotices($Packages, [string]$Sysroot) {
    $text = [Text.StringBuilder]::new()
    [void]$text.AppendLine('Sidestep for Windows | Third-party notices')
    [void]$text.AppendLine('See LibWebP-LICENSE.txt for the libwebp 1.6.0 and libsharpyuv notice.')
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
    if ($version.ProductVersion -cne $package.version -or $version.OriginalFilename -cne $Filename) {
        throw "The Windows executable must be $Filename version $($package.version)."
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
    # Cargo reuses the same output path across feature sets. Preserve each
    # variant immediately so the ZIP always contains the standard edition.
    [IO.File]::Copy($exe,(Join-Path $stage $Filename))
}

function New-SidestepArchive([string]$Path, [string]$Source) {
    $exe = Join-Path $stage 'Sidestep.exe'
    # An explicit list keeps developer settings, local profiles and debug symbols
    # out of the portable archive even if they exist next to a build.
    $files = [ordered]@{
        "$binary.exe" = $exe
        'LibWebP-LICENSE.txt' = Join-Path $root 'third_party\libwebp\LibWebP-LICENSE.txt'
    }
    foreach ($relative in @(
        'LICENSE','README.md','CHANGELOG.md','docs/USAGE.md','docs/PETS.md','docs/BUILDING.md','docs/RELEASING.md',
        'assets/branding/logo.png','assets/branding/social-preview.png','docs/images/pet.png','docs/images/agents.png',
        'adapters/README.md','adapters/notify.cjs','adapters/notify.sh','adapters/mcp.cjs','adapters/tests.cjs',
        'adapters/codex/hooks.json','adapters/claude/settings.json'
    )) { $files[$relative] = Join-Path $root $relative }
    $copyright = Join-Path $sysroot 'share\doc\rust\COPYRIGHT-library.html'
    if ([IO.File]::Exists($copyright)) { $files['Rust-stdlib-notices.html'] = $copyright }
    $generated = [ordered]@{
        'Sidestep.portable' = "Keep this file beside $binary.exe to store preferences, pets and downloads in the data folder."
        'THIRD-PARTY-NOTICES.txt' = $notices
    }
    $hashes = [ordered]@{}
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $archive = [IO.Compression.ZipFile]::Open($Path, [IO.Compression.ZipArchiveMode]::Create)
        try {
            $stamp = [DateTimeOffset][IO.File]::GetLastWriteTimeUtc($exe)
            foreach ($name in @($files.Keys) + @($generated.Keys)) {
                if ($files.Contains($name)) { $bytes = [IO.File]::ReadAllBytes($files[$name]) }
                else { $bytes = [Text.Encoding]::UTF8.GetBytes($generated[$name]) }
                if (!$bytes.Length) { throw "Empty release entry $name." }
                $hashes[$name] = [Convert]::ToHexString($sha.ComputeHash($bytes)).ToLowerInvariant()
                if ($name -cne 'Sidestep.portable') {
                    $sourcePath = Join-Path $Source $name
                    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($sourcePath))
                    [IO.File]::WriteAllBytes($sourcePath,$bytes)
                }
                $entry = $archive.CreateEntry($name)
                $entry.LastWriteTime = $stamp
                $stream = $entry.Open()
                try { $stream.Write($bytes, 0, $bytes.Length) } finally { $stream.Dispose() }
            }
        } finally { $archive.Dispose() }

        # Reopen and hash each uncompressed entry before replacing the last ZIP.
        $view = [IO.Compression.ZipFile]::OpenRead($Path)
        try {
            if ($view.Entries.Count -ne $hashes.Count) { throw 'Unexpected ZIP entry count.' }
            foreach ($item in $hashes.GetEnumerator()) {
                $stream = $view.GetEntry($item.Key).Open()
                try {
                    if ([Convert]::ToHexString($sha.ComputeHash($stream)).ToLowerInvariant() -cne $item.Value) {
                        throw "ZIP verification failed for $($item.Key)."
                    }
                } finally { $stream.Dispose() }
            }
        } finally { $view.Dispose() }
    } finally { $sha.Dispose() }
    return $hashes
}

$out = [IO.Directory]::CreateDirectory($out).FullName
$stageName = 'sidestep-' + [guid]::NewGuid().ToString('N')
$stage = [IO.Directory]::CreateDirectory((Join-Path $out $stageName)).FullName
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
$previousPin = $env:SIDESTEP_WEB_PAYLOAD
$previousNotices = $env:SIDESTEP_RELEASE_NOTICES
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
        & cargo test --release --locked --bin Sidestep
        if ($LASTEXITCODE) { throw 'Sidestep release tests failed.' }
        & cargo test --release --locked --features web-setup --bin SidestepSetup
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
    Build-SidestepBinary $binary 'Sidestep.exe'
    Build-SidestepBinary $binary $portableName 'standalone'

    $zip = Join-Path $stage $archiveName
    $source = Join-Path $stage 'files'
    $hashes = New-SidestepArchive $zip $source
    $pin = [ordered]@{
        version = $package.version
        bytes = [IO.FileInfo]::new($zip).Length
        sha256 = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
        files = $hashes
    }
    [IO.File]::WriteAllText((Join-Path $stage 'payload.json'), ($pin | ConvertTo-Json -Compress -Depth 4))
    & (Join-Path $PSScriptRoot 'setup-msi.ps1') -Files $source -OutputPath (Join-Path $stage 'Sidestep.msi') -Verify:$Verify
    $env:SIDESTEP_WEB_PAYLOAD = $stage
    Build-SidestepBinary 'SidestepSetup' $setupName 'web-setup'

    $downloads = @($portableName,$setupName,$archiveName)
    $sums = foreach ($name in $downloads) {
        $digest = (Get-FileHash -LiteralPath (Join-Path $stage $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$digest  $name"
    }
    [IO.File]::WriteAllText((Join-Path $stage 'SHA256SUMS.txt'), ($sums -join [char]10) + [char]10, [Text.Encoding]::ASCII)
    & (Join-Path $PSScriptRoot 'test-downloads.ps1') -Artifacts $stage
    foreach ($name in $downloads + 'SHA256SUMS.txt') {
        [IO.File]::Move((Join-Path $stage $name),(Join-Path $out $name),$true)
    }
    Write-Output "Sidestep $($package.version) | Verified $($hashes.Count) ZIP entries | $out"
    Write-Output $sums
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    $env:SIDESTEP_WEB_PAYLOAD = $previousPin
    $env:SIDESTEP_RELEASE_NOTICES = $previousNotices
    Pop-Location
    $resolved = (Resolve-Path -LiteralPath $stage).ProviderPath
    if ([IO.Path]::GetDirectoryName($resolved) -eq [IO.Path]::TrimEndingDirectorySeparator($out) -and
        [IO.Path]::GetFileName($resolved) -eq $stageName -and
        !([IO.File]::GetAttributes($resolved) -band [IO.FileAttributes]::ReparsePoint)) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
