param([Parameter(Mandatory)][string]$PackageRoot,[string]$Version='Aventures test 0.3')
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath($PackageRoot)
$names=@('la-taverne-native.exe','taverne-update-helper.exe','Demarrer-Aventures.cmd','GUIDE.md','DEPENDENCIES.md',
    'Addon/LaTaverne/LaTaverne.toc','Addon/LaTaverne/LaTaverne.lua','Addon/LaTaverne/Sections.lua','Addon/LaTaverne/Interface.lua','Addon/LaTaverne/DungeonBridge.lua','Addon/LaTaverne/Economy.lua')
Import-Module (Join-Path $PSScriptRoot 'Installer.Core.psm1') -Force
$names += @(Get-LicenseFiles $root)
$files=@(foreach($name in $names){
    $path=Join-Path $root $name
    if(-not(Test-Path -LiteralPath $path -PathType Leaf)){throw "Fichier manquant : $name"}
    [ordered]@{path=$name;sha256=(Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()}
})
$manifest=[ordered]@{schema=1;channel='aventures-test';version=$Version;files=$files}
$json=$manifest|ConvertTo-Json -Depth 5
[IO.File]::WriteAllText((Join-Path $root 'package-manifest.json'),$json,(New-Object Text.UTF8Encoding($false)))
Write-Output 'Empreintes du paquet Aventures créées. Ce manifeste local vérifie lʼintégrité, pas une signature de publication.'
