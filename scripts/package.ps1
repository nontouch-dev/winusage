# Build the release zip: dist\WinUsage-<version>.zip with winusage.exe,
# check.cmd and README-TH.txt (from packaging\), LICENSE.txt and THIRD_PARTY.md.
#
# The release build here remaps build-machine paths (they embed the Windows
# user name in panic locations) and fails if the user name is still in the exe.
# It uses its own target folder, so a running winusage.exe is not in the way.
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$name = "WinUsage-$version"

# Same flags as .cargo\config.toml (CARGO_ENCODED_RUSTFLAGS replaces them),
# plus path remapping. The last matching prefix wins, so specific ones go last.
$userHome = $env:USERPROFILE
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $userHome '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $userHome '.rustup' }
$flags = @(
    '-C', 'target-feature=+crt-static',
    "--remap-path-prefix=$userHome=~",
    "--remap-path-prefix=$cargoHome=/cargo",
    "--remap-path-prefix=$rustupHome=/rustup",
    "--remap-path-prefix=$root=/winusage"
)
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
try {
    cargo build --release --target-dir target\package
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
}
$exe = Join-Path $root 'target\package\release\winusage.exe'

# Refuse to ship the user name (as 8-bit or UTF-16 text).
$bytes = [IO.File]::ReadAllBytes($exe)
$latin1 = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
$needle = $env:USERNAME
$wide = ($needle.ToCharArray() | ForEach-Object { "$_`0" }) -join ''
foreach ($text in @($needle, $wide)) {
    if ($latin1.IndexOf($text, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "winusage.exe still contains the user name '$needle'; not packaging."
    }
}

# Stage the folder: .cmd as UTF-8 without BOM (cmd would print the BOM),
# the guide with a BOM so every Notepad shows Thai.
$dist = Join-Path $root 'dist'
$stage = Join-Path $dist $name
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe $stage
function Write-Crlf($from, $to, $bom) {
    $text = [IO.File]::ReadAllText((Join-Path $root $from), [Text.Encoding]::UTF8)
    $text = ($text -replace "`r?`n", "`r`n").Replace('{version}', $version)
    [IO.File]::WriteAllText((Join-Path $stage $to), $text, (New-Object Text.UTF8Encoding $bom))
}
Write-Crlf 'packaging\check.cmd' 'check.cmd' $false
Write-Crlf 'packaging\README-TH.txt' 'README-TH.txt' $true
# MIT and the crates' licenses ask for their notices to travel with the exe.
Write-Crlf 'LICENSE' 'LICENSE.txt' $false
Write-Crlf 'THIRD_PARTY.md' 'THIRD_PARTY.md' $false

# Windows' own tar writes a standard zip (forward slashes, UTF-8 names).
# Files sit at the zip root, with no WinUsage-<version> folder, so the path
# WinGet installs to stays the same from one version to the next (Start
# with Windows keeps pointing at it). Explorer's "Extract All" still makes a
# folder named after the zip.
$zip = Join-Path $dist "$name.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $stage @(Get-ChildItem $stage -Name)
if ($LASTEXITCODE -ne 0) { throw 'zip failed' }

$hash = (Get-FileHash $zip -Algorithm SHA256).Hash
$size = [math]::Round((Get-Item $zip).Length / 1MB, 1)
Write-Output "Packaged $zip ($size MB)"
Write-Output "SHA-256 $hash"
