$ErrorActionPreference='Stop'
$nativeRoot=Split-Path $PSScriptRoot -Parent
$secrets=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'runtime/local-secrets.json') -Raw | ConvertFrom-Json
$testBinary=Get-ChildItem -LiteralPath (Join-Path $nativeRoot 'target/release/deps') -Filter 'la_taverne_native-*.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (!$testBinary) { throw 'Compiler les tests release avant cet essai.' }
$oldCode=[Environment]::GetEnvironmentVariable('TAVERNE_GROUP_CODE','Process')
$oldApi=[Environment]::GetEnvironmentVariable('TAVERNE_SMOKE_API','Process')
try {
    $env:TAVERNE_GROUP_CODE=$secrets.code
    $env:TAVERNE_SMOKE_API='http://127.0.0.1:8791'
    & $testBinary.FullName --exact network::tests::livekit_loopback_chat_voice_and_jukebox --ignored --nocapture 2>&1 | Tee-Object -FilePath (Join-Path $PSScriptRoot 'runtime/livekit-smoke.log')
    if ($LASTEXITCODE -ne 0) { throw 'Echec du test media natif. Consulter server/runtime/livekit-smoke.log.' }
} finally {
    [Environment]::SetEnvironmentVariable('TAVERNE_GROUP_CODE',$oldCode,'Process')
    [Environment]::SetEnvironmentVariable('TAVERNE_SMOKE_API',$oldApi,'Process')
}
