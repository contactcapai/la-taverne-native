# La Taverne 0.2.9 — volume musique plus progressif

Le curseur du Jukebox affiche maintenant un pourcentage de 0 à 100, avec une progression douce et des pas de 0,1 point. Les faibles niveaux occupent une plus grande partie du curseur : un ancien réglage de 0,03 s'affiche à environ 31,1 %, pour la même intensité sonore. Zéro coupe complètement la musique ; 100 % conserve le maximum précédent.

Le volume initial passe de 0,35 à 0,03 pour les nouveaux profils et les réglages absents ou invalides. Les niveaux déjà enregistrés sont conservés, y compris un volume nul. L'ouverture de la fenêtre ne réécrit pas le volume à partir du pourcentage arrondi.

Le réglage reste personnel, pour le DJ comme pour les compagnons : il agit sur le mélange d'écoute local, après réception ou décodage. Il ne change ni les voix, ni le volume général, ni les échantillons musicaux publiés dans le salon. Le Jukebox YouTube audio de la 0.2.8 et le raccourci micro sont conservés.

## Implémentation

Le champ `music_volume` du profil conserve un gain linéaire afin de rester compatible avec les versions précédentes. Seule la présentation change : `pourcentage = 100 × racine_cubique(gain)` et `gain = (pourcentage / 100)^3`. Les valeurs non finies sont traitées et les bornes sont conservées. À 30 %, le gain est 0,027 ; à 30,1 %, il est environ 0,02727.

## Vérifications

Quatre contrôles de régression couvrent la conservation des réglages existants et leur sérialisation, la précision à faible volume avec le silence exact, le mélange stéréo avec une voix dont le niveau reste inchangé et l'ouverture répétée du vrai curseur sans modification du gain enregistré. La validation de la suite client est consignée dans `server/runtime/music-volume-029-tests.log` ; la compilation dans `server/runtime/music-volume-029-build.log`.

Résultat : 98 tests réussis, aucun échec, 4 essais externes laissés désactivés. Les connexions utilisées par les tests réseau de cette suite sont locales ; aucune écoute humaine ni nouveau test YouTube distant n'est revendiqué pour ce changement de curseur.

La compilation de distribution a réussi. Le contrôle visuel interne a produit les 20 vues habituelles sans réseau ni microphone. La vue `server/runtime/music-volume-029-renders/18-jukebox-playing.png` confirme l'affichage de 31,1 % au réglage initial, avec les commandes et l'explication visibles.

## Distribution

La 0.2.8 étant déjà publiée, ses fichiers et empreintes restent inchangés. Le correctif constitue une nouvelle version 0.2.9, préparée localement. Sa publication automatique demande un nouveau manifeste signé ; elle n'est pas effectuée par cette correction. Les outils YouTube et leurs licences restent inclus dans l'exécutable comme en 0.2.8.

**Publiée le 2026-11-11** sur le canal (`native.json` 0.2.9, signature vérifiée depuis l’URL publique, exe et zip téléchargés avec les empreintes attendues). Les fichiers 0.2.8 et 0.2.7 ainsi que `youtube-player-0.2.6.html` restent en ligne ; ancien manifeste dans `backups/native.json.0.2.8`.
