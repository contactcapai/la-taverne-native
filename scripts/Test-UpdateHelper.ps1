param([string]$RustCompiler = 'rustc')
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$fixture = Join-Path $project ('server/runtime/update-repair-041/e2e-' + [guid]::NewGuid().ToString('N'))
$app = Join-Path $fixture 'app'
$profile = Join-Path $fixture 'profile'
$updates = Join-Path $profile 'updates'
New-Item -ItemType Directory -Force -Path $app,$updates | Out-Null
$encoding = New-Object Text.UTF8Encoding($false)
$oldSource = Join-Path $fixture 'old.rs'
$newSource = Join-Path $fixture 'new.rs'
[IO.File]::WriteAllText($oldSource, '#![windows_subsystem = "windows"]
fn main() { std::thread::sleep(std::time::Duration::from_secs(30)); }
', $encoding)
[IO.File]::WriteAllText($newSource, '#![windows_subsystem = "windows"]
fn main() {
    std::fs::write("fixture-started.txt", b"new client started").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(3));
}
', $encoding)
$client = Join-Path $app 'la-taverne-native.exe'
$staged = Join-Path $updates 'la-taverne-native-9.9.9.exe'
& $RustCompiler --edition 2021 -C 'target-feature=+crt-static' $oldSource -o $client
if ($LASTEXITCODE -ne 0) { throw 'Compilation fixture ancienne version refusée.' }
& $RustCompiler --edition 2021 -C 'target-feature=+crt-static' $newSource -o $staged
if ($LASTEXITCODE -ne 0) { throw 'Compilation fixture nouvelle version refusée.' }
$helper = Join-Path $app 'taverne-update-helper.exe'
Copy-Item -LiteralPath (Join-Path $project 'assets/update-helper/taverne-update-helper.exe') -Destination $helper
$oldHash = (Get-FileHash -LiteralPath $client -Algorithm SHA256).Hash
$newHash = (Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash
$size = (Get-Item -LiteralPath $staged).Length
$savedData = [Environment]::GetEnvironmentVariable('TAVERNE_NATIVE_DATA','Process')
$parentProcess = $null
$helperProcess = $null
try {
    $env:TAVERNE_NATIVE_DATA = $profile
    $parentProcess = Start-Process -FilePath $client -PassThru -WindowStyle Hidden
    $arguments = @(('"' + $client + '"'), ('"' + $staged + '"'), $newHash, $size, $parentProcess.Id)
    $helperProcess = Start-Process -FilePath $helper -ArgumentList $arguments -PassThru -WindowStyle Hidden
    Start-Sleep -Milliseconds 500
    if ((Get-FileHash -LiteralPath $client -Algorithm SHA256).Hash -ne $oldHash) { throw 'Le client a été remplacé avant sa fermeture.' }
    $parentProcess.Kill()
    $parentProcess.WaitForExit()
    if (-not $helperProcess.WaitForExit(30000)) { throw 'Assistant bloqué.' }
    if ($helperProcess.ExitCode -ne 0) {
        $errorFile = Join-Path $updates 'last-update-error.txt'
        if (Test-Path -LiteralPath $errorFile) { throw ([IO.File]::ReadAllText($errorFile)) }
        throw 'Assistant en échec sans diagnostic.'
    }
    if ((Get-FileHash -LiteralPath $client -Algorithm SHA256).Hash -ne $newHash) { throw 'Nouvelle version incorrecte.' }
    if ((Get-FileHash -LiteralPath ($client + '.previous') -Algorithm SHA256).Hash -ne $oldHash) { throw 'Sauvegarde ancienne version incorrecte.' }
    if (-not (Test-Path -LiteralPath (Join-Path $app 'fixture-started.txt'))) { throw 'Nouvelle version non démarrée.' }
    Write-Output 'PASS: waits for parent, installs verified bytes, keeps previous and restarts the new client (isolated executable fixtures).'
    Write-Output ('Fixture: ' + $fixture)
} finally {
    foreach ($process in @($parentProcess,$helperProcess)) {
        if ($null -ne $process -and -not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
        if ($null -ne $process) { $process.Dispose() }
    }
    [Environment]::SetEnvironmentVariable('TAVERNE_NATIVE_DATA',$savedData,'Process')
}
