# RouteCraft 試作版のビルド・検査・試験・zip作成
# 使い方: plugin フォルダで  pwsh ./build.ps1   （試験を省くときは -SkipTest）
param([switch]$SkipTest)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot

Push-Location "$here/routecraft-src"
try {
    cargo build --release --target wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) { throw 'cargo build に失敗しました' }
} finally { Pop-Location }

wasm-tools component new "$here/routecraft-src/target/wasm32-unknown-unknown/release/routecraft_src.wasm" -o "$here/routecraft/routecraft.wasm"
if ($LASTEXITCODE -ne 0) { throw 'wasm-tools component new に失敗しました' }

solidcraft-cli plugin check "$here/routecraft"
if ($LASTEXITCODE -ne 0) { throw 'plugin check に失敗しました' }

if (-not $SkipTest) {
    solidcraft-cli plugin test "$here/routecraft" --require-cases
    if ($LASTEXITCODE -ne 0) { throw 'plugin test に失敗しました' }
}

# 配布用zip（tests は含めない）
$dist = New-Item -ItemType Directory -Force "$here/dist"
$zip = Join-Path $dist 'routecraft.zip'
if (Test-Path $zip) { Remove-Item $zip -Confirm:$false }
Compress-Archive -Path "$here/routecraft/plugin.json", "$here/routecraft/routecraft.wasm" -DestinationPath $zip
solidcraft-cli plugin check $zip
if ($LASTEXITCODE -ne 0) { throw 'zip の plugin check に失敗しました' }
Write-Host "作成: $zip"
