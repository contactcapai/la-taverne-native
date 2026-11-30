Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
Import-Module (Join-Path $PSScriptRoot 'Installer.Core.psm1') -Force
$workspace=Split-Path $PSScriptRoot -Parent
$fixture=Join-Path $workspace ('server\runtime\addon-check\installer-fixture-'+[Guid]::NewGuid())
$package=Join-Path $fixture 'package'
$root=Join-Path $fixture 'LaTaverneAventures'
$game=Join-Path $fixture 'World of Warcraft\_forever_'
New-Item -ItemType Directory -Path (Join-Path $package 'Addon\LaTaverne'),(Join-Path $game 'Interface\AddOns'),(Join-Path $game 'WTF') -Force|Out-Null
function Assert([bool]$Condition,[string]$Message){if(-not $Condition){throw $Message}}
function Expect-Failure([scriptblock]$Action,[string]$Message){try{&$Action|Out-Null}catch{return};throw $Message}
function Manifest { & (Join-Path $PSScriptRoot 'Prepare-PackageManifest.ps1') -PackageRoot $package | Out-Null }
foreach($name in @('la-taverne-native.exe','taverne-update-helper.exe','Demarrer-Aventures.cmd','GUIDE.md','DEPENDENCIES.md')){[IO.File]::WriteAllText((Join-Path $package $name),'test v1')}
foreach($name in @('LaTaverne.toc','LaTaverne.lua','Sections.lua','Interface.lua','DungeonBridge.lua','Economy.lua')){[IO.File]::WriteAllText((Join-Path $package ('Addon\LaTaverne\'+$name)),'addon v1')}
[IO.File]::WriteAllText((Join-Path $game 'Wow.exe'),'synthetic game — never executed')
[IO.File]::WriteAllText((Join-Path $game 'WTF\untouched.txt'),'saved character data')
New-Item -ItemType Directory -Path (Join-Path $package 'licenses/nested') -Force|Out-Null
[IO.File]::WriteAllText((Join-Path $package 'licenses/README.md'),'notices')
[IO.File]::WriteAllText((Join-Path $package 'licenses/nested/LICENSE'),'nested notice')
Manifest
$options=@{PackageRoot=$package;InstallRoot=$root;WowFolder=$game;ProcessProvider={@()};TestOnly=$true}
$first=Install-TavernePackage @options
Assert (Test-Path -LiteralPath (Join-Path $first.InstallPath 'aventures-test.installation')) 'Installation marker absent'
Assert ((Get-Content -LiteralPath (Join-Path $first.InstallPath 'licenses/nested/LICENSE') -Raw) -eq 'nested notice') 'Nested license absent'
Assert (Test-Path -LiteralPath (Join-Path $first.InstallPath 'DEPENDENCIES.md')) 'Dependencies notice absent'
Assert ((Get-Content -LiteralPath (Join-Path $first.InstallPath 'Demarrer-Aventures.cmd') -Raw).Contains('LaTaverneNative-AddonPrototype')) 'Test profile not isolated'
Assert ((Get-Content -LiteralPath (Join-Path $game 'WTF\untouched.txt') -Raw) -eq 'saved character data') 'WTF modified'
[IO.File]::WriteAllText((Join-Path $package 'la-taverne-native.exe'),'test v2')
[IO.File]::WriteAllText((Join-Path $package 'Addon\LaTaverne\LaTaverne.lua'),'addon v2')
Manifest
$second=Install-TavernePackage @options
Assert ((Get-Content -LiteralPath (Join-Path $second.InstallPath 'la-taverne-native.exe') -Raw) -eq 'test v2') 'Application not updated'
Assert ((Get-Content -LiteralPath (Join-Path $second.AppBackup 'la-taverne-native.exe') -Raw) -eq 'test v1') 'Application backup missing'
Assert ((Get-Content -LiteralPath (Join-Path $second.AddonBackup 'LaTaverne.lua') -Raw) -eq 'addon v1') 'Addon backup missing'
Assert ((Get-Content -LiteralPath (Join-Path $game 'Interface\AddOns\LaTaverne\LaTaverne.lua') -Raw) -eq 'addon v2') 'Addon not updated'
$busy=$options.Clone();$busy.ProcessProvider={@([pscustomobject]@{Name='Wow'})}
Expect-Failure {Install-TavernePackage @busy} 'Running game was ignored'
Assert ((Get-Content -LiteralPath (Join-Path $second.InstallPath 'la-taverne-native.exe') -Raw) -eq 'test v2') 'Busy refusal changed current app'
$late=$options.Clone();$counter=[pscustomobject]@{Calls=0}
$late.ProcessProvider={ $counter.Calls++; if($counter.Calls -gt 1){@('Wow')}else{@()} }.GetNewClosure()
Expect-Failure {Install-TavernePackage @late} 'Game starting during staging was ignored'
Assert ((Get-Content -LiteralPath (Join-Path $second.InstallPath 'la-taverne-native.exe') -Raw) -eq 'test v2') 'Late process refusal changed app'
Expect-Failure {Install-TavernePackage -PackageRoot $package -InstallRoot (Join-Path $fixture 'LaTaverneNative') -ProcessProvider {@()}} 'Production destination accepted'
[IO.File]::WriteAllText((Join-Path $package 'GUIDE.md'),'tampered')
Expect-Failure {Install-TavernePackage @options} 'Tampered package accepted'
Manifest
# Hold the old application open without delete sharing, forcing failure after addon swap.
$locked=Join-Path $second.InstallPath 'la-taverne-native.exe'
$stream=[IO.File]::Open($locked,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
try { Expect-Failure {Install-TavernePackage @options} 'Locked application should fail and restore addon' }
finally {$stream.Dispose()}
Assert ((Get-Content -LiteralPath (Join-Path $game 'Interface\AddOns\LaTaverne\LaTaverne.lua') -Raw) -eq 'addon v2') 'Addon rollback failed'
Assert ((Get-Content -LiteralPath $locked -Raw) -eq 'test v2') 'Original application lost'
# Refuse an unmarked existing directory even if its folder name is correct.
$marker=Join-Path $second.InstallPath 'aventures-test.installation'
Move-Item -LiteralPath $marker -Destination ($marker+'.test-hidden')
try {Expect-Failure {Install-TavernePackage @options} 'Unmarked installation accepted'}
finally {Move-Item -LiteralPath ($marker+'.test-hidden') -Destination $marker}
Assert ((Get-Content -LiteralPath (Join-Path $game 'WTF\untouched.txt') -Raw) -eq 'saved character data') 'WTF changed during rollback'
Write-Output 'PASS: fresh install, update, backups, isolated profile, process guard, production refusal, integrity, rollback, nested licenses, dependency notice, WTF preservation.'
Write-Output ('Synthetic fixture retained: '+$fixture)
