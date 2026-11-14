param([Parameter(Mandatory)][string]$PackageRoot,[string]$Version='Aventures test 0.3')
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath($PackageRoot)
if(-not(Test-Path -LiteralPath (Join-Path $root 'la-taverne-native.exe') -PathType Leaf)){throw 'Copiez le binaire final dans le paquet avant cette commande.'}
foreach($name in @('Installer-La-Taverne.cmd','Installer.ps1','Installer.Core.psm1')){
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination (Join-Path $root $name) -Force
}
$launcher=Join-Path $root 'Demarrer-Aventures.cmd'
$body=[IO.File]::ReadAllText($launcher)
if(-not $body.Contains('TAVERNE_NATIVE_TEST_CHANNEL=1')){
    if(-not $body.Contains('setlocal')){throw 'Lanceur de test non reconnu.'}
    $body=$body.Replace('setlocal',"setlocal`r`nset `"TAVERNE_NATIVE_TEST_CHANNEL=1`"")
    [IO.File]::WriteAllText($launcher,$body,[Text.Encoding]::ASCII)
}
[IO.File]::WriteAllText((Join-Path $root 'aventures-test.installation'),$Version,(New-Object Text.UTF8Encoding($true)))
& (Join-Path $PSScriptRoot 'Prepare-PackageManifest.ps1') -PackageRoot $root -Version $Version
Import-Module (Join-Path $PSScriptRoot 'Installer.Core.psm1') -Force
$null=Get-PackageManifest $root
Write-Output 'Assistant copié, marqueur test créé, paquet vérifié. Aucun programme installé ou lancé.'
