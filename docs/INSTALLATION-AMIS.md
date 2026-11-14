# Installation simple — La Taverne Aventures (test)

## Pour les amis

1. Décompresser **tout** le paquet Aventures dans un dossier.
2. Double-cliquer **Installer-La-Taverne.cmd**.
3. Choisir le dossier World of Warcraft si l’assistant ne l’a pas trouvé. L’installation de l’addon peut être décochée pour essayer l’application seule.
4. Fermer WoW et La Taverne, puis cliquer **Installer / mettre à jour**.
5. Ouvrir le raccourci **La Taverne - Aventures (test)** sur le Bureau.

Aucun compte administrateur n’est requis si le dossier WoW est accessible en écriture à l’utilisateur. Si Windows en refuse l’accès, l’assistant affiche l’erreur sans changer les permissions. Le dossier WTF et les sauvegardes des personnages ne sont jamais modifiés.

L’application s’installe dans `%LOCALAPPDATA%\Programs\LaTaverneAventures\current`. Le profil reste `%LOCALAPPDATA%\LaTaverneNative-AddonPrototype`, le même que les essais précédents : personnages et réglages sont conservés. Le dossier et le profil de la Taverne habituelle restent séparés. Un répertoire existant sans marqueur d’installation de test est refusé.

Pour mettre à jour cette version de test, décompresser le nouveau paquet et relancer le même assistant. Il remplace les fichiers de l’application et de l’addon après préparation complète et conserve la version précédente. Il n’est pas nécessaire de copier manuellement les fichiers Lua ou de refaire les réglages.

## Mise à jour habituelle et version de test

Le canal natif **existe déjà**, avec manifeste signé Ed25519, empreinte SHA-256 et téléchargement HTTPS. Sa dernière version documentée dans le projet est 0.2.9. Il n’est pas modifié ni publié par cet assistant.

La version Aventures est protégée du canal habituel par un marqueur `aventures-test.installation` voisin de l’exécutable et par `TAVERNE_NATIVE_TEST_CHANNEL=1` dans le lanceur. Le client bloque les vérifications et installations du canal habituel lorsqu’un de ces témoins est présent, même si l’ancien profil contient encore l’adresse du canal. Aucun paramètre utilisateur n’est effacé pour obtenir cette séparation.

Le manifeste local `package-manifest.json` sert à détecter un paquet incomplet ou altéré ; il ne remplace pas la signature de publication et ne constitue pas une signature de confiance. Ne diffuser que le paquet préparé par le projet.

`DEPENDENCIES.md` et tout le dossier `licenses/` (y compris ses sous-dossiers) sont vérifiés par les empreintes et copiés avec l’application installée. La préparation refuse les liens et jonctions dans ces notices et borne leur taille.

Après validation de cette version, une publication de production devra porter une version supérieure à 0.2.9 (au moins 0.2.10), aligner Cargo.toml et Cargo.lock, compiler avec le serveur/canal/clé publique attendus, puis suivre `distribution-native/PUBLIER-UNE-MISE-A-JOUR.md`. Aucune clé privée, aucun code de groupe et aucune sauvegarde personnelle ne doivent entrer dans le paquet.

L’updater actuel met à jour l’exécutable, **pas automatiquement les fichiers de l’addon**. L’assistant complet couvre les deux dans cette version. Une évolution possible consiste à embarquer les quatre fichiers de l’addon dans le binaire signé, puis proposer leur installation lorsque WoW est fermé. Cette évolution n’est pas annoncée comme déjà disponible.

## Sauvegardes et reprise

- Ancienne application : `%LOCALAPPDATA%\Programs\LaTaverneAventures\backups\<identifiant>\app`.
- Ancien addon : `_forever_\Interface\LaTaverneBackups\<identifiant>\previous`.
- En cas d’échec de la bascule, la version précédente est restaurée ; le contenu préparé ou ayant échoué est conservé pour diagnostic, sans suppression récursive.
- WoW et La Taverne sont vérifiés avant la préparation puis juste avant le remplacement. L’assistant ne ferme aucun programme de force.
- Les chemins sont résolus et contrôlés ; liens symboliques et jonctions sont refusés. Les bascules utilisent des renommages de répertoires sur le même volume pour éviter les copies partielles.

## Préparer le paquet final

Après la dernière compilation, placer dans `dist/La-Taverne-Aventures` :

- `la-taverne-native.exe` et `taverne-update-helper.exe` ;
- `Demarrer-Aventures.cmd` et `GUIDE.md` ;
- `Addon/LaTaverne/LaTaverne.toc`, `LaTaverne.lua`, `Interface.lua`, `DungeonBridge.lua` ;
- `DEPENDENCIES.md` depuis `docs/DEPENDENCIES.md` et le dossier complet `licenses/` depuis `docs/licenses/` (y compris `music-tools/`).

Puis, depuis `rust-native` :

```powershell
.\scripts\Prepare-InstallerPackage.ps1 -PackageRoot .\dist\La-Taverne-Aventures
```

Avant la copie des notices, actualiser leur inventaire avec `scripts/Refresh-LicenseInventory.ps1` (Cargo hors ligne, aucune compilation). Cette commande conserve les textes amont et actualise les versions ainsi que les empreintes.

Cette commande copie les trois fichiers de l’assistant, marque le paquet comme test, protège le lanceur, calcule les empreintes puis vérifie le paquet. **La refaire après tout changement d’un fichier couvert par les empreintes.** Elle n’installe rien, ne lance pas le client et ne publie rien.

## Validation effectuée

`scripts/Test-Installer.ps1` utilise exclusivement une arborescence synthétique dans `server/runtime/addon-check`, avec faux exécutables jamais lancés. Vérifications : installation initiale, mise à jour, sauvegardes de l’app et de l’addon, conservation du profil, jeu ouvert, refus de destination habituelle, empreinte incorrecte, refus de dossier non marqué et conservation de WTF. Un fichier d’application volontairement verrouillé provoque un échec après la bascule de l’addon : le test vérifie le retour arrière.

Les scripts sont analysés par le parseur PowerShell et exécutés sous Windows PowerShell 5.1. L’aperçu de l’assistant est obtenu par `DrawToBitmap` de sa propre fenêtre, avec le bouton d’installation désactivé. Il ne s’agit pas d’une installation réelle.
