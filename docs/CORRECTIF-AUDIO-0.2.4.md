# Essai du correctif audio 0.2.4

Signalement : grésillements dans les conversations à plusieurs, sans Jukebox.

Modifications client uniquement : conservation bornée des blocs micro quand la file partagée est occupée, réserve de sortie de 20 ms pour les contentions courtes, interpolation linéaire de la sortie (notamment 48 kHz vers 44,1 kHz). Aucun changement du serveur ni des réglages personnels.

Validation : `cargo test --release --offline --locked --bin audio-check` : 14 tests réussis, dont trois nouveaux tests de conservation des blocs, lecture sous contention et conversion à 44,1 kHz. Ces résultats ne prouvent pas la disparition du grésillement sur les postes des utilisateurs.

Essai : fermer l'ancienne application, extraire entièrement le paquet d'essai, lancer son `la-taverne-native.exe`. Faire utiliser cette version aux participants, puis parler chacun à son tour et ensemble, sans musique. Comparer aussi le retour micro local. Revenir à la 0.2.3 en fermant la version d'essai et en relançant le raccourci habituel.

Limites : pas de mesure acoustique réelle ; une contention prolongée ou un blocage de l'interface peut encore interrompre le son, car le transport traverse toujours la boucle graphique. La réserve ajoute environ 20 ms à la lecture. Aucun changement automatique du débruitage ou des effets de voix.

Publication : version candidate locale, pas encore signée ni publiée. Le dossier de déploiement historique et son archive conservent leur ancien client ; utiliser ce nouveau paquet pour l'essai. Après validation conversationnelle, suivre `distribution-native/PUBLIER-UNE-MISE-A-JOUR.md` pour publier la 0.2.4. Aucun redéploiement API/LiveKit nécessaire pour ces modifications.
