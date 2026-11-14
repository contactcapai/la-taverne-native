$ErrorActionPreference='Stop'
$nativeRoot=Split-Path $PSScriptRoot -Parent
$runtime=Join-Path $PSScriptRoot 'runtime'
$testName=[regex]::Match((Get-Content -LiteralPath (Join-Path $runtime 'local-youtube-tests.log') -Raw),'la_taverne_native-[0-9a-f]+\.exe').Value
if (!$testName) {throw 'Compiler les tests avant cet essai.'}
$testBinary=Join-Path $nativeRoot ('target/release/deps/'+$testName)
$names=@('TAVERNE_GROUP_CODE','TAVERNE_SMOKE_API','TAVERNE_NATIVE_DATA')
$saved=@{}
foreach($name in $names){$saved[$name]=[Environment]::GetEnvironmentVariable($name,'Process')}
try {
    $env:TAVERNE_GROUP_CODE=(Get-Content -LiteralPath (Join-Path $runtime 'local-secrets.json') -Raw | ConvertFrom-Json).code
    $env:TAVERNE_SMOKE_API='http://127.0.0.1:8791'
    $env:TAVERNE_NATIVE_DATA=Join-Path $runtime 'local-youtube-proof-profile'
    $testProcess=Start-Process -FilePath $testBinary -ArgumentList @('--exact','network::tests::local_youtube_reaches_another_native_client','--ignored','--nocapture') -WindowStyle Hidden -PassThru -Wait -RedirectStandardOutput (Join-Path $runtime 'local-youtube-reception.log') -RedirectStandardError (Join-Path $runtime 'local-youtube-reception.stderr.log')
    if ($testProcess.ExitCode -ne 0) {throw 'Le test de réception a échoué : consulter le rapport local.'}
    Get-Content -LiteralPath (Join-Path $env:TAVERNE_NATIVE_DATA 'music-reception-proof.json')
} finally {
    foreach($name in $names){
        if($null -eq $saved[$name]){Remove-Item -LiteralPath ('Env:'+$name) -ErrorAction SilentlyContinue}
        else{[Environment]::SetEnvironmentVariable($name,$saved[$name],'Process')}
    }
}
