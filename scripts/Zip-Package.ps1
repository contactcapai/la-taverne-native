param([Parameter(Mandatory)][string]$Source,[Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.IO.Compression
$root=(Resolve-Path -LiteralPath $Source).Path
$destinationPath=[IO.Path]::GetFullPath($Destination)
if($destinationPath.StartsWith($root.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)){throw "Le ZIP doit être à l’extérieur du dossier source."}
$stream=[IO.File]::Open($destinationPath,[IO.FileMode]::Create,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
try{
    $zip=New-Object IO.Compression.ZipArchive($stream,[IO.Compression.ZipArchiveMode]::Create,$true)
    try{
        foreach($file in Get-ChildItem -LiteralPath $root -File -Recurse | Sort-Object FullName){
            if(($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0){throw 'Lien dans le paquet.'}
            $name=$file.FullName.Substring($root.Length+1).Replace('\','/')
            $entry=$zip.CreateEntry($name,[IO.Compression.CompressionLevel]::Optimal)
            $stamp=$file.LastWriteTime
            if($stamp.Year -lt 1980 -or $stamp.Year -gt 2107){$stamp=[datetime]'2000-01-01'}
            $entry.LastWriteTime=[DateTimeOffset]$stamp
            $inputFile=$file.OpenRead();$outputFile=$entry.Open()
            try{$inputFile.CopyTo($outputFile)}finally{$outputFile.Dispose();$inputFile.Dispose()}
        }
    }finally{$zip.Dispose()}
}finally{$stream.Dispose()}
$check=[IO.Compression.ZipFile]::OpenRead($destinationPath)
try{Write-Output ('ZIP créé : '+$destinationPath+' — '+$check.Entries.Count+' fichiers.')}finally{$check.Dispose()}
