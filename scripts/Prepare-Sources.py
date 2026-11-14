"""Create a reproducible source ZIP from an explicit project allowlist, without runtime data."""
from pathlib import Path
import os
import zipfile
root=Path(__file__).resolve().parent.parent
version='0.4.0'
destination=root/'dist'/f'LaTaverne-{version}-Sources.zip'
folders=['src','addon','assets','docs','scripts','vendor','.cargo','server']
blocked={'.git','target','runtime','dist','node_modules','__pycache__','.venv'}
files=[]
for folder in folders:
    for directory, children, names in os.walk(root/folder, followlinks=False):
        children[:] = [name for name in children
                       if name not in blocked and not (Path(directory)/name).is_symlink()]
        for filename in names:
            path=Path(directory)/filename
            if not path.is_file() or path.is_symlink(): continue
            name=path.name.lower()
            if name=='.env' or (name.endswith(('.env','.seed','.pem','.key','.pfx','.p12')) and not name.endswith('.example')): continue
            files.append(path)
for name in ['Cargo.toml','Cargo.lock','build.rs','README.md','Demarrer.cmd','Construire.ps1','distribution-native/public-key.txt','distribution-native/PUBLIER-UNE-MISE-A-JOUR.md']:
    files.append(root/name)
for name in ['PUBLICATION.md','notes.txt','native.json']:
    path=root/'distribution-native'/version/name
    if path.exists(): files.append(path)
with zipfile.ZipFile(destination,'w',zipfile.ZIP_DEFLATED,compresslevel=6,strict_timestamps=False) as archive:
    for path in sorted(set(files)):
        archive.write(path,'rust-native/'+path.relative_to(root).as_posix())
with zipfile.ZipFile(destination) as archive:
    if archive.testzip() is not None: raise RuntimeError('Corrupt ZIP')
    print(f'Sources: {len(archive.infolist())} files, {destination.stat().st_size} bytes')
