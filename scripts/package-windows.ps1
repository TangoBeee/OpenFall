$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
# Slower to build and a sixth smaller; only packages need that.
if (!$env:CARGO_PROFILE_RELEASE_LTO) { $env:CARGO_PROFILE_RELEASE_LTO = "fat" }
if (!$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS) { $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "1" }
cargo build --workspace --release --locked
if ($LASTEXITCODE) { throw 'Release build failed' }
$desktop = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).packages |
    Where-Object name -eq 'openfall'
if (!$desktop.version) { throw 'Missing package version' }

# The speech program that people agree to download needs these from Microsoft, and a new Windows lacks them.
$studio = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
$runtime = 'msvcp140.dll','vcruntime140.dll','vcruntime140_1.dll','vcomp140.dll' | ForEach-Object {
    $file = Get-ChildItem "$studio\VC\Redist\MSVC\*\x64\Microsoft.VC*\$_" -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1
    if (!$file) { throw "Missing $_ of Visual Studio" }
    $file.FullName
}

$out = New-Item -ItemType Directory -Force dist
$stage = New-Item -ItemType Directory "build/windows-$([guid]::NewGuid())" -Force
try {
    Copy-Item target/release/openfall.exe,target/release/openfall-runner.exe,target/release/openfall-start.exe,packaging/windows/openfall.ico,LICENSE,THIRD-PARTY.md,README.md,SECURITY.md $stage.FullName
    $speech = New-Item -ItemType Directory "$stage/speech"
    Copy-Item $runtime $speech.FullName
    Compress-Archive "$stage/*" "$out/Openfall-Windows.zip" -Force
    $compiler = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if (!$compiler) { $compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" }
    & $compiler "/DVersion=$($desktop.version)" "/DStage=$stage" "/O$out" packaging/windows/openfall.iss
    if ($LASTEXITCODE) { throw 'Installer build failed' }
} finally {
    Remove-Item $stage.FullName -Recurse -Force
}
