param([string]$MediaExecutable = (Join-Path $PSScriptRoot 'tools/livekit-server.exe'))
$ErrorActionPreference = 'Stop'
$nativeRoot = Split-Path $PSScriptRoot -Parent
$apiExecutable = Join-Path $nativeRoot 'target/release/taverne-api.exe'
$runtimeDirectory = Join-Path $PSScriptRoot 'runtime'
if (!(Test-Path -LiteralPath $apiExecutable)) { throw 'Compiler les exécutables avec cargo build --release --bins depuis rust-native.' }
if (!(Test-Path -LiteralPath $MediaExecutable)) { throw 'Fournir le serveur média officiel avec -MediaExecutable ou placer livekit-server.exe dans server/tools. Voir server/README.md.' }
New-Item -ItemType Directory -Force -Path $runtimeDirectory | Out-Null
$secretsPath = Join-Path $runtimeDirectory 'local-secrets.json'
if (Test-Path -LiteralPath $secretsPath) {
    $localSecrets = Get-Content -LiteralPath $secretsPath -Raw | ConvertFrom-Json
    if ($localSecrets.secret.Length -lt 32 -or $localSecrets.code.Length -lt 24) { throw 'Secrets de test locaux invalides.' }
} else {
    $localSecrets = @{secret = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32)); code = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(24))}
    $localSecrets | ConvertTo-Json | Set-Content -LiteralPath $secretsPath
}
$pidFile = Join-Path $runtimeDirectory 'processes.json'
if (Test-Path -LiteralPath $pidFile) {
    foreach ($entry in (Get-Content -LiteralPath $pidFile -Raw | ConvertFrom-Json)) {
        $existing = Get-Process -Id $entry.id -ErrorAction SilentlyContinue
        if ($existing -and $existing.Path -eq $entry.path) { throw 'Une session locale est déjà lancée. Utiliser Stop-Local.ps1 avant de relancer.' }
    }
}
$config = (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'livekit-isolated.example.yaml') -Raw).Replace('REPLACE_NATIVE_API_KEY','native-local-test').Replace('REPLACE_WITH_RANDOM_SECRET_AT_LEAST_32_CHARS',$localSecrets.secret)
$configPath = Join-Path $runtimeDirectory 'livekit.yaml'
Set-Content -LiteralPath $configPath -Value $config
$started = @()
$names = @('LIVEKIT_API_KEY','LIVEKIT_API_SECRET','LIVEKIT_INTERNAL_URL','LIVEKIT_PUBLIC_URL','TAVERNE_GROUP_CODE','TAVERNE_API_BIND','TAVERNE_STATE_FILE','TAVERNE_MUSIC_TOOLS','TAVERNE_MUSIC_CACHE')
$previous = @{}
foreach ($name in $names) { $previous[$name] = [Environment]::GetEnvironmentVariable($name,'Process') }
try {
    $media = Start-Process -FilePath (Resolve-Path -LiteralPath $MediaExecutable).Path -ArgumentList @('--config',('"' + $configPath + '"')) -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $runtimeDirectory 'media.stdout.log') -RedirectStandardError (Join-Path $runtimeDirectory 'media.stderr.log')
    $started += @{id=$media.Id;path=(Resolve-Path -LiteralPath $MediaExecutable).Path}
    $env:LIVEKIT_API_KEY='native-local-test'
    $env:LIVEKIT_API_SECRET=$localSecrets.secret
    $env:LIVEKIT_INTERNAL_URL='http://127.0.0.1:17880'
    $env:LIVEKIT_PUBLIC_URL='ws://127.0.0.1:17880'
    $env:TAVERNE_GROUP_CODE=$localSecrets.code
    $env:TAVERNE_API_BIND='127.0.0.1:8791'
    $env:TAVERNE_STATE_FILE=Join-Path $runtimeDirectory 'admission.json'
    $nativeMusicTools=Join-Path $PSScriptRoot 'tools/music'
    if (!$env:TAVERNE_MUSIC_TOOLS -and (Test-Path -LiteralPath (Join-Path $nativeMusicTools 'yt-dlp.exe')) -and (Test-Path -LiteralPath (Join-Path $nativeMusicTools 'ffmpeg.exe'))) {$env:TAVERNE_MUSIC_TOOLS=$nativeMusicTools}
    if (!$env:TAVERNE_MUSIC_CACHE) {$env:TAVERNE_MUSIC_CACHE=Join-Path $runtimeDirectory 'music-cache'}
    $api = Start-Process -FilePath $apiExecutable -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $runtimeDirectory 'api.stdout.log') -RedirectStandardError (Join-Path $runtimeDirectory 'api.stderr.log')
    $started += @{id=$api.Id;path=$apiExecutable}
    $started | ConvertTo-Json | Set-Content -LiteralPath $pidFile
    $ready=$false
    for ($attempt=0;$attempt -lt 20;$attempt++) {
        Start-Sleep -Milliseconds 500
        if ($media.HasExited -or $api.HasExited) { throw 'Un serveur local s''est arrêté. Consulter server/runtime/*.log.' }
        try { $response=Invoke-RestMethod -Uri 'http://127.0.0.1:8791/ready' -TimeoutSec 2; if ($response.ok) {$ready=$true;break} } catch { }
    }
    if (!$ready) { throw 'Le serveur média local ne répond pas. Consulter server/runtime/*.log.' }
    Write-Host 'Serveurs locaux prêts. Adresse client : http://127.0.0.1:8791'
    Write-Host ('Code privé conservé dans ' + $secretsPath + ' (champ code).')
    Write-Host 'Arrêt : server/Stop-Local.ps1. Aucun serveur distant modifié.'
} catch {
    foreach ($entry in $started) { $process=Get-Process -Id $entry.id -ErrorAction SilentlyContinue; if ($process -and $process.Path -eq $entry.path) {Stop-Process -Id $entry.id} }
    throw
} finally {
    foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name,$previous[$name],'Process') }
}

