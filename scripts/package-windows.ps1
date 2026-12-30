$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
# Slower to build and a sixth smaller; only packages need that.
$env:CARGO_PROFILE_RELEASE_LTO = "fat"; $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "1"
cargo build --workspace --release --locked
if ($LASTEXITCODE) { throw 'Release build failed' }
$desktop = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).packages |
    Where-Object name -eq 'openfall'
if (!$desktop.version) { throw 'Missing package version' }

$out = New-Item -ItemType Directory -Force dist
$stage = New-Item -ItemType Directory "build/windows-$([guid]::NewGuid())" -Force
try {
    Copy-Item target/release/openfall.exe,target/release/openfall-runner.exe,target/release/openfall-start.exe,packaging/windows/openfall.ico,LICENSE,THIRD-PARTY.md,README.md,SECURITY.md $stage.FullName
    Compress-Archive "$stage/*" "$out/Openfall-Windows.zip" -Force
    $compiler = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if (!$compiler) { $compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" }
    & $compiler "/DVersion=$($desktop.version)" "/DStage=$stage" "/O$out" packaging/windows/openfall.iss
    if ($LASTEXITCODE) { throw 'Installer build failed' }
} finally {
    Remove-Item $stage.FullName -Recurse -Force
}
