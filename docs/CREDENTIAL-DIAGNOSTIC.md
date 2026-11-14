# Diagnostic du coffre Windows — 8 novembre 2026

Le test Rust `credentials::native::tests::isolated_credential_roundtrip` échoue à l'appel `CredWriteW`. Ses journaux sont `server/runtime/credential-smoke.log` et `.stderr.log` ; le message actuel du client ne conserve pas le code Windows détaillé.

Un diagnostic indépendant PowerShell/C# a reproduit l'appel via un processus enfant masqué avec `Start-Process -Wait`, dans le même mode d'exécution autorisé que le test. Chaque essai utilisait uniquement une nouvelle cible aléatoire `fr.association.lataverne/native/TEST-WINAPI-…` et le texte synthétique de 19 octets du test. Aucune autre entrée n'a été lue, énumérée ou modifiée. Un bloc `finally` aurait supprimé la seule cible d'essai si l'écriture avait réussi ; toutes les écritures ont échoué, donc aucune entrée n'a été créée.

Résultat confirmé, y compris avec capture immédiate du dernier code d'erreur **dans le wrapper C#**, puis avec une structure blittable à pointeurs explicites :

| Contrôle | Résultat |
| --- | --- |
| Architecture | 64 bits |
| Taille de CREDENTIALW | 80 octets |
| Offset du pointeur CredentialBlob / UserName | 40 / 72 |
| Paramètres | GENERIC = 1 ; LOCAL_MACHINE = 2 ; flags = 0 |
| Représentation | cible/nom UTF-16 ; blob synthétique UTF-8 de 19 octets |
| CredWriteW | FALSE |
| Code Win32 immédiatement capturé | **8 — ERROR_NOT_ENOUGH_MEMORY** |
| Code 1312 — ERROR_NO_SUCH_LOGON_SESSION | **Non observé** |
| Entrée créée / nettoyage requis | Aucune / non |

La variante à pointeurs bruts reprend la représentation mémoire utilisée par le code Rust ; elle écarte une simple confusion de marshalling des chaînes C#. Journaux détaillés : `server/runtime/credential-native-probe-immediate.log` et `credential-native-probe-raw.log`. Les scripts de diagnostic restent dans `server/runtime`, hors du paquet client.

Le fait établi est un refus de l'appel Windows dans ce contexte d'exécution, également hors du code de l'application. Le code 8 ne suffit pas à prouver un manque de RAM physique, une absence de session utilisateur ou une cause précise liée au profil Windows. Le journal Rust ne fournissant pas son propre GetLastError, son code détaillé ne peut pas être affirmé identique au diagnostic indépendant. Aucune erreur de disposition de structure n'a été mise en évidence, et aucune correction de source n'a été appliquée pendant la compilation finale.

**La mémorisation dans le coffre Windows reste donc non validée en exécution.** Il faut refaire le test isolé dans une session Windows interactive habituelle et capturer immédiatement GetLastError si le refus persiste ; la réussite des tests purement locaux ne remplace pas ce contrôle.

Références officielles : [CredWriteW](https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credwritew) décrit le rattachement au contexte de connexion et l'usage de GetLastError ; [codes Win32 0–499](https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499-) identifie le code 8 ; [codes Win32 1300–1699](https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--1300-1699-) identifie le code 1312.
