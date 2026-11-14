Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-FullPath([string]$Path) {
    if ([string]::IsNullOrWhiteSpace($Path)) { throw 'Chemin vide.' }
    return [IO.Path]::GetFullPath($Path).TrimEnd([IO.Path]::DirectorySeparatorChar)
}
function Assert-ChildPath([string]$Path, [string]$Root) {
    $full = Get-FullPath $Path
    $base = (Get-FullPath $Root) + [IO.Path]::DirectorySeparatorChar
    if (-not $full.StartsWith($base, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Chemin hors du dossier prévu : $full"
    }
    return $full
}
function Assert-NoReparse([string]$Path) {
    $cursor = Get-FullPath $Path
    while ($cursor) {
        if (Test-Path -LiteralPath $cursor) {
            $item = Get-Item -LiteralPath $cursor -Force
            if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw "Les liens et jonctions ne sont pas acceptés pour lʼinstallation : $cursor"
            }
        }
        $parent = [IO.Directory]::GetParent($cursor)
        if ($null -eq $parent) { break }
        $cursor = $parent.FullName
    }
}
function Resolve-WowClient([string]$Folder) {
    $folder = Get-FullPath $Folder
    Assert-NoReparse $folder
    $client = if (Test-Path -LiteralPath (Join-Path $folder '_forever_') -PathType Container) {
        Join-Path $folder '_forever_'
    } else { $folder }
    if ((Split-Path $client -Leaf) -ne '_forever_' -or
        -not (Test-Path -LiteralPath (Join-Path $client 'Wow.exe') -PathType Leaf) -or
        -not (Test-Path -LiteralPath (Join-Path $client 'Interface') -PathType Container)) {
        throw 'Choisissez World of Warcraft ou son sous-dossier _forever_ (avec Wow.exe et Interface).'
    }
    Assert-NoReparse $client
    return $client
}
function Test-TaverneProcesses {
    return @(Get-Process -Name 'Wow','WowClassic','WowB','la-taverne-native','taverne-update-helper' -ErrorAction SilentlyContinue)
}
function Get-LicenseFiles([string]$PackageRoot) {
    $root=Get-FullPath $PackageRoot
    $licenses=Assert-ChildPath (Join-Path $root 'licenses') $root
    Assert-NoReparse $licenses
    if(-not(Test-Path -LiteralPath $licenses -PathType Container)){throw 'Paquet incomplet : dossier licenses absent.'}
    $queue=New-Object 'Collections.Generic.Queue[string]'
    $names=New-Object 'Collections.Generic.List[string]'
    $queue.Enqueue($licenses)
    [long]$bytes=0
    $entries=0
    while($queue.Count -gt 0){
        $dir=$queue.Dequeue()
        foreach($item in Get-ChildItem -LiteralPath $dir -Force){
            $entries++; if($entries -gt 10000){throw 'Trop de fichiers ou dossiers de licences.'}
            $full=Assert-ChildPath $item.FullName $licenses
            if(($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0){throw 'Lien ou jonction dans les notices de licences.'}
            if($item.PSIsContainer){$queue.Enqueue($full)}else{
                $bytes+=$item.Length
                if($item.Length -gt 8388608 -or $bytes -gt 33554432 -or $names.Count -ge 2000){throw 'Notices de licences trop volumineuses.'}
                $names.Add($full.Substring($root.Length+1).Replace('\','/'))
            }
        }
    }
    if($names.Count -eq 0){throw 'Dossier licenses vide.'}
    return @($names.ToArray() | Sort-Object)
}
function Get-PackageManifest([string]$PackageRoot) {
    $root = Get-FullPath $PackageRoot
    Assert-NoReparse $root
    $path = Join-Path $root 'package-manifest.json'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw 'Paquet incomplet : package-manifest.json absent.' }
    if ((Get-Item -LiteralPath $path).Length -gt 1048576) { throw 'Manifeste trop volumineux.' }
    $manifest = Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($manifest.channel -ne 'aventures-test' -or $manifest.schema -ne 1) { throw 'Ce programme accepte uniquement le paquet Aventures de test.' }
    $expected = @('la-taverne-native.exe','taverne-update-helper.exe','Demarrer-Aventures.cmd','GUIDE.md','DEPENDENCIES.md',
        'Addon/LaTaverne/LaTaverne.toc','Addon/LaTaverne/LaTaverne.lua','Addon/LaTaverne/Interface.lua','Addon/LaTaverne/DungeonBridge.lua','Addon/LaTaverne/Economy.lua')
    $expected += @(Get-LicenseFiles $root)
    if (@($manifest.files).Count -ne $expected.Count) { throw 'Liste des fichiers du paquet invalide.' }
    foreach ($name in $expected) {
        $entry = @($manifest.files | Where-Object { $_.path -ceq $name })
        if ($entry.Count -ne 1 -or $entry[0].sha256 -notmatch '^[0-9a-fA-F]{64}$') { throw "Empreinte absente : $name" }
        $file = Assert-ChildPath (Join-Path $root $name) $root
        Assert-NoReparse $file
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Paquet incomplet : $name" }
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ine $entry[0].sha256) { throw "Fichier abîmé ou modifié : $name. Décompressez à nouveau le paquet complet." }
    }
    return $manifest
}
function Install-TavernePackage {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][string]$PackageRoot,
        [Parameter(Mandatory)][string]$InstallRoot,
        [string]$WowFolder,
        [string]$ShortcutFolder,
        [scriptblock]$ProcessProvider = { Test-TaverneProcesses },
        [scriptblock]$BeforeCommit = {},
        [switch]$TestOnly
    )
    # TestOnly is restricted to a dedicated sandbox, never a user's AppData or game.
    $root = Get-FullPath $InstallRoot
    if ((Split-Path $root -Leaf) -ne 'LaTaverneAventures') { throw 'Dossier dʼinstallation réservé : LaTaverneAventures.' }
    if ($TestOnly -and $root -notmatch '[\\/]installer-fixture-[a-f0-9-]+[\\/]LaTaverneAventures$') { throw 'Mode test réservé à une arborescence synthétique.' }
    Assert-NoReparse $root
    $package = Get-FullPath $PackageRoot
    $manifest = Get-PackageManifest $package
    if (@(& $ProcessProvider).Count -gt 0) { throw 'Fermez WoW et La Taverne, puis cliquez à nouveau sur Installer / mettre à jour.' }
    $client = if ($WowFolder) { Resolve-WowClient $WowFolder } else { $null }
    if ($TestOnly -and $client -and -not $client.StartsWith((Split-Path $root -Parent) + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Le jeu de test doit rester dans la même arborescence synthétique.' }
    $current = Assert-ChildPath (Join-Path $root 'current') $root
    if (Test-Path -LiteralPath $current) {
        Assert-NoReparse $current
        $marker = Join-Path $current 'aventures-test.installation'
        if (-not (Test-Path -LiteralPath $marker -PathType Leaf)) { throw 'Ce dossier ne contient pas une installation Aventures de test reconnue. Aucun remplacement effectué.' }
    }
    $id = [Guid]::NewGuid().ToString()
    $stage = Assert-ChildPath (Join-Path $root ('staging-' + $id)) $root
    $backup = Assert-ChildPath (Join-Path $root ('backups\' + $id)) $root
    Assert-NoReparse $stage
    Assert-NoReparse $backup
    $addon = $null; $addonStage = $null; $addonBackup = $null
    New-Item -ItemType Directory -Path $stage -Force | Out-Null
    New-Item -ItemType Directory -Path $backup -Force | Out-Null
    $appMoved = $false; $appInstalled = $false; $addonMoved = $false; $addonInstalled = $false
    try {
        foreach ($name in @('la-taverne-native.exe','taverne-update-helper.exe','Demarrer-Aventures.cmd','GUIDE.md','DEPENDENCIES.md')) {
            Copy-Item -LiteralPath (Join-Path $package $name) -Destination (Join-Path $stage $name)
        }
        foreach($entry in $manifest.files){
            if($entry.path.StartsWith('licenses/',[StringComparison]::Ordinal)){
                $destination=Assert-ChildPath (Join-Path $stage $entry.path) $stage
                New-Item -ItemType Directory -Path (Split-Path $destination -Parent) -Force | Out-Null
                Copy-Item -LiteralPath (Join-Path $package $entry.path) -Destination $destination
            }
        }
        # Installed launcher keeps the existing isolated test profile, never production.
        $launcher = @'
@echo off
setlocal
set "TAVERNE_NATIVE_DATA=%LOCALAPPDATA%\LaTaverneNative-AddonPrototype"
set "TAVERNE_NATIVE_TEST_CHANNEL=1"
start "" "%~dp0la-taverne-native.exe"
'@
        Set-Content -LiteralPath (Join-Path $stage 'Demarrer-Aventures.cmd') -Value $launcher -Encoding ASCII
        Set-Content -LiteralPath (Join-Path $stage 'aventures-test.installation') -Value $manifest.version -Encoding UTF8
        if ($client) {
            $interface = Join-Path $client 'Interface'
            $addons = Assert-ChildPath (Join-Path $interface 'AddOns') $client
            Assert-NoReparse $addons
            New-Item -ItemType Directory -Path $addons -Force | Out-Null
            $addon = Assert-ChildPath (Join-Path $addons 'LaTaverne') $addons
            Assert-NoReparse $addon
            $addonWork = Assert-ChildPath (Join-Path $interface ('LaTaverneBackups\' + $id)) $client
            Assert-NoReparse $addonWork
            $addonStage = Assert-ChildPath (Join-Path $addonWork 'new') $addonWork
            $addonBackup = Assert-ChildPath (Join-Path $addonWork 'previous') $addonWork
            New-Item -ItemType Directory -Path $addonStage -Force | Out-Null
            foreach ($name in @('LaTaverne.toc','LaTaverne.lua','Interface.lua','DungeonBridge.lua','Economy.lua')) {
                Copy-Item -LiteralPath (Join-Path $package ('Addon\LaTaverne\' + $name)) -Destination (Join-Path $addonStage $name)
            }
        }
        & $BeforeCommit | Out-Null
        # A second process check closes the gap while staging large native binaries.
        if (@(& $ProcessProvider).Count -gt 0) { throw 'WoW ou La Taverne vient de démarrer. Fermez-le et relancez lʼinstallation.' }
        if ($addon) {
            if (Test-Path -LiteralPath $addon) { [IO.Directory]::Move($addon, $addonBackup); $addonMoved = $true }
            [IO.Directory]::Move($addonStage, $addon); $addonInstalled = $true
        }
        if (Test-Path -LiteralPath $current) { [IO.Directory]::Move($current, (Join-Path $backup 'app')); $appMoved = $true }
        [IO.Directory]::Move($stage, $current); $appInstalled = $true
    } catch {
        $failure = $_
        # Preserve failed new content as well; no recursive deletion is necessary.
        if ($appInstalled -and (Test-Path -LiteralPath $current)) { [IO.Directory]::Move($current, (Assert-ChildPath (Join-Path $backup 'failed-app') $root)) }
        if ($appMoved) { [IO.Directory]::Move((Join-Path $backup 'app'), $current) }
        if ($addonInstalled -and (Test-Path -LiteralPath $addon)) { [IO.Directory]::Move($addon, (Assert-ChildPath (Join-Path (Split-Path $addonBackup -Parent) 'failed-addon') $client)) }
        if ($addonMoved) { [IO.Directory]::Move($addonBackup, $addon) }
        throw $failure
    }
    $shortcutStatus = 'Non demandé'
    if ($ShortcutFolder -and -not $TestOnly) {
        try {
            $desktop = Get-FullPath $ShortcutFolder
            $shell = New-Object -ComObject WScript.Shell
            $shortcut = $shell.CreateShortcut((Join-Path $desktop 'La Taverne - Aventures (test).lnk'))
            $shortcut.TargetPath = Join-Path $current 'Demarrer-Aventures.cmd'
            $shortcut.WorkingDirectory = $current
            $shortcut.IconLocation = (Join-Path $current 'la-taverne-native.exe') + ',0'
            $shortcut.Description = 'La Taverne — carnet dʼaventures (version de test)'
            $shortcut.Save()
            $shortcutStatus = 'Créé sur le Bureau'
        } catch { $shortcutStatus = 'Non créé ; ouvrez Demarrer-Aventures.cmd dans le dossier installé.' }
    }
    [pscustomobject]@{ InstallPath=$current; AddonPath=$addon; AppBackup=(Join-Path $backup 'app'); AddonBackup=$addonBackup; Shortcut=$shortcutStatus; Version=$manifest.version }
}
Export-ModuleMember -Function Resolve-WowClient, Get-PackageManifest, Get-LicenseFiles, Install-TavernePackage, Test-TaverneProcesses
