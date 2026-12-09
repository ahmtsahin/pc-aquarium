<#
Builds the release exe without any local paths inside it.

A plain `cargo build --release` leaves the full paths of your home folder and of this project in
the exe: they are part of the error messages of the libraries it is built with. This script maps
those paths to short neutral names, so the file you publish says nothing about your computer.

Usage:  powershell -File tools\release.ps1
        powershell -File tools\release.ps1 -TargetDir D:\builds\pc-aquarium

The exe appears in target\release\pc-aquarium.exe (or in the folder given with -TargetDir).
#>
param([string]$TargetDir)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent

# When several prefixes match a path, the last one given wins: general ones first.
$maps = @("$env:USERPROFILE=home")
foreach ($extra in @($env:CARGO_HOME, $env:RUSTUP_HOME)) {
    if ($extra) { $maps += "$extra=tools" }
}
$maps += "$root=."
if ($TargetDir) { $maps += "$TargetDir=target" }

# Cargo reads the flags from this variable separated by the "unit separator" character, so paths
# with spaces in them survive.
$env:CARGO_ENCODED_RUSTFLAGS = ($maps | ForEach-Object { "--remap-path-prefix=$_" }) -join [char]0x1f

$cargoArgs = @("build", "--release", "--locked", "--manifest-path", (Join-Path $root "Cargo.toml"))
if ($TargetDir) { $cargoArgs += @("--target-dir", $TargetDir) }
& cargo @cargoArgs
exit $LASTEXITCODE
