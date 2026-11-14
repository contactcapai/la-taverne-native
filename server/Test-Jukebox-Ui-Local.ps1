param([switch]$Online,[ValidatePattern('^[a-zA-Z0-9_-]{1,40}$')][string]$Scenario='jukebox-ux')
$ErrorActionPreference = 'Stop'
$nativeRoot = Split-Path $PSScriptRoot -Parent
$runtime = Join-Path $PSScriptRoot 'runtime'
$appFolder = Join-Path $runtime ($Scenario+'-app')
$profile = Join-Path $runtime ($Scenario+'-profile')
New-Item -ItemType Directory -Force -Path $appFolder,$profile | Out-Null
$exe = Join-Path $appFolder 'la-taverne-native.exe'
Copy-Item -LiteralPath (Join-Path $nativeRoot 'target/release/la-taverne-native.exe') -Destination $exe -Force
# The nonexistent input deliberately prevents microphone capture. The music is
# decoded and published in the local test room; the device output stays silent.
$settings = @{server='http://127.0.0.1:8791';auto_connect=$true;name='Essai Jukebox';input_device='Diagnostic sans microphone';master_volume=0.0;movement_enabled=$false;cheers_enabled=$false;entrance='none';mic_shortcut=@{enabled=$false}}
[IO.File]::WriteAllText((Join-Path $profile 'client.json'), (@{settings=$settings}|ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
$names = @('TAVERNE_NATIVE_DATA','TAVERNE_NATIVE_DIAGNOSTIC_CODE','TAVERNE_NATIVE_DIAGNOSTIC_MUSIC','TAVERNE_NATIVE_DIAGNOSTIC_TRACK','TAVERNE_NATIVE_DIAGNOSTIC_DURATION','TAVERNE_NATIVE_RENDER_CHECK')
$saved = @{}
foreach($name in $names){$saved[$name]=[Environment]::GetEnvironmentVariable($name,'Process');Remove-Item -LiteralPath ('Env:'+$name) -ErrorAction SilentlyContinue}
$client = $null
try {
    $env:TAVERNE_NATIVE_DATA=$profile
    $env:TAVERNE_NATIVE_DIAGNOSTIC_CODE=(Get-Content -LiteralPath (Join-Path $runtime 'local-secrets.json') -Raw|ConvertFrom-Json).code
    $env:TAVERNE_NATIVE_DIAGNOSTIC_MUSIC='1'
    if($Online){$env:TAVERNE_NATIVE_DIAGNOSTIC_TRACK='dQw4w9WgXcQ';$env:TAVERNE_NATIVE_DIAGNOSTIC_DURATION='213'}
    $startedAt=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $client=Start-Process -FilePath $exe -WorkingDirectory $appFolder -WindowStyle Normal -PassThru -RedirectStandardOutput (Join-Path $runtime ($Scenario+'-app.stdout.log')) -RedirectStandardError (Join-Path $runtime ($Scenario+'-app.stderr.log'))
    Start-Sleep -Seconds $(if($Online){45}else{22})
    if($client.HasExited){throw "Le client de diagnostic s’est arrêté (code $($client.ExitCode))."}
    $state=Get-Content -LiteralPath (Join-Path $profile 'diagnostic-state.json') -Raw|ConvertFrom-Json
    if($state.atMs -lt $startedAt){throw 'Le diagnostic ne provient pas du lancement en cours.'}
    $state|Select-Object connected,microphone,musicPositionMs,musicPaused,musicSource,youtubeOpen,status|ConvertTo-Json
    if(!$state.connected -or $state.microphone -or $state.musicPaused -or $state.musicPositionMs -lt 8000){throw 'La lecture depuis le parcours Lire ne progresse pas normalement.'}
    if($Online -and ($state.youtubeOpen -or !$state.musicSource.StartsWith('youtube-audio:'))){throw 'La lecture YouTube ne passe pas par la piste audio native.'}
    & (Join-Path $PSScriptRoot 'Save-Client-Proof-Local.ps1') -ExpectedName 'Essai Jukebox' -Scenario $Scenario
} finally {
    foreach($name in $names){if($null -eq $saved[$name]){Remove-Item -LiteralPath ('Env:'+$name) -ErrorAction SilentlyContinue}else{[Environment]::SetEnvironmentVariable($name,$saved[$name],'Process')}}
    if($client -and !$client.HasExited){
        $current=Get-Process -Id $client.Id -ErrorAction SilentlyContinue
        if($current -and $current.Path -eq $exe){Stop-Process -Id $client.Id}
    }
}
