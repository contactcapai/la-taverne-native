# Stabilité du microphone — modifications et diagnostic

## Ce que le code a permis d’établir

Le client natif n’active pas le gain automatique de LiveKit : `auto_gain_control`, `noise_suppression` et `echo_cancellation` y sont explicitement désactivés. Le traitement de bruit est réalisé dans le client, avant l’envoi. Jusqu’ici, le gain du microphone transmis au processeur était fixé à 1,0.

Le coupe-bruit dépend de la probabilité de parole fournie par RNNoise. Il pouvait fermer après 250 ms de confiance insuffisante, avec seulement 20 ms de fermeture. Une voix douce, une syllabe ou une pause mal classée peut donc provoquer une chute rapide du niveau traité. Cela constitue une cause plausible des coupures perçues, pas une reproduction du problème rencontré par tous les joueurs.

Le niveau du retour casque était présent dans les réglages mais n’était pas appliqué au moteur. Il est maintenant indépendant du volume envoyé aux amis.

## Changements réalisés

| Élément | Comportement |
| --- | --- |
| Coupe-bruit | Maintien de 450 ms et fermeture progressive de 120 ms ; ouverture en 8 ms et hystérésis conservée. |
| Gain du micro | Réglage manuel fixe de 0 à 2 ; variation lissée sur 50 ms pour un changement de facteur 1. Aucun gain automatique ajouté. |
| Anciens profils | Gain 1,0 par défaut : les profils existants gardent leur niveau. Les valeurs invalides sont corrigées à 1,0, les valeurs hors limites sont bornées. |
| Vumètres | Entrée brute et signal traité, avant la commande de coupure du micro. Aucun son n’est enregistré pour ce diagnostic. |
| Saturation de l’entrée | Détection d’échantillons proches du maximum, avec indication maintenue 2 secondes. Ce témoin indique un risque d’écrêtage ; il ne mesure pas les réglages Windows. |
| Retour casque | Volume indépendant appliqué uniquement à l’écoute locale, sans modifier la capture envoyée ni les voix des compagnons. |
| Coupure du micro | La coupure explicite reste immédiate et vide toujours les files ; elle ne dépend pas de la fermeture progressive du coupe-bruit. |

Le maintien plus long du coupe-bruit laisse passer un peu plus longtemps le bruit de fond après la parole. Il ne modifie pas les volumes Windows, les pilotes, ni les réglages individuels des compagnons.

## Essai conseillé dans l’interface

1. Utiliser un casque et activer temporairement le retour de voix.
2. Essayer **Voix stable** : voix naturelle, réduction de bruit active, coupe-bruit désactivé, gain 1,0. Il s’agit d’un choix explicite ; le profil enregistré n’est pas remplacé automatiquement.
3. Parler normalement puis doucement. Comparer les deux niveaux. L’entrée brute montre le signal reçu du périphérique ; le second niveau montre le signal après les traitements de La Taverne.
4. En cas de variation persistante, essayer **Micro brut (diagnostic)** : voix naturelle, sans réduction de bruit et sans coupe-bruit, gain 1,0. Si le niveau brut change déjà soudainement, chercher du côté du périphérique, de son logiciel ou du pilote. Si seul le niveau traité change, comparer avec et sans réduction de bruit.
5. Si l’entrée approche la saturation, diminuer le niveau du microphone dans son logiciel ou dans Windows. Un gain logiciel plus faible ne répare pas un signal déjà écrêté à l’entrée.
6. Désactiver le retour de voix après l’essai. Pour vérifier le résultat reçu, faire ensuite un essai avec un compagnon.

La réduction de bruit peut encore atténuer certains sons : le mode brut est utile pour distinguer ce traitement d’un problème de périphérique. Les pertes réseau et les pauses de lecture peuvent produire des coupures à la réception ; aucun essai réseau réel avec les amis n’a été réalisé ici.

## Amplification d’un compagnon

Le réglage existant de volume individuel autorise jusqu’à 1000 %. Il est conservé pour compatibilité. Une forte amplification peut saturer le mélange ; mieux vaut corriger le niveau du microphone de la personne avant d’amplifier beaucoup sa voix à la réception. Aucun réglage existant n’a été écrasé.

## Validation

Tests ciblés : maintien et fermeture du coupe-bruit, absence de marche de gain lors d’un changement manuel, stabilité d’un signal constant, sécurité des valeurs invalides, conservation des anciens profils, séparation du retour casque et du signal envoyé, réinitialisation des indicateurs à l’arrêt, ainsi que les tests existants du traitement vocal et des files audio. Les tests utilisent des signaux synthétiques et ne sollicitent aucun microphone.

Résultat du 12 novembre 2026 : **22 tests réussis** (7 DSP, 14 moteur audio, 1 migration du gain). Journaux dans `server/runtime/addon-check/audio-stability-*-tests.log`. Les 7 tests DSP ont été lancés par Cargo ; les deux filtres suivants ont été exécutés sur le même binaire de tests compilé, en attente explicite de fin du processus Windows.

Ces contrôles valident les changements logiciels. Ils ne prouvent pas que toutes les variations entendues en situation réelle viennent du coupe-bruit ; un essai avec les périphériques et la connexion des joueurs reste nécessaire.
