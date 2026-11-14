# Passage de relais — Atelier 0.5.0

La version 0.5.0 est préparée localement. Aucun fichier n'a été publié et aucun
manifeste de production n'a été signé pendant ce travail.

## Travail livré

Atelier natif Rust/egui dans l'espace principal : navigation latérale, catalogue
virtualisé, fiche de recette, courses regroupées, favoris et origine des données.
Historique local des observations, graphiques AH et connecteur web AHledger avec
choix explicite du marché. Le correctif de mise à jour 0.4.1 reste présent.

La finition visuelle avant publication est décrite dans
`FINITIONS-ATELIER-0.5.0.md` : navigation illustrée, tableaux, fiches et graphiques
harmonisés. Les fichiers de distribution 0.5.0 sont reconstruits avec cette finition.

Consulter `ATELIER-AH-0.5.0.md` et `VALIDATION-ATELIER-0.5.0.md` pour les limites
des prix, les résultats vérifiés et les essais qui nécessitent une vraie connexion.

## Vérification avant publication

1. Tester le paquet `dist/La-Taverne-Native-0.5.0` depuis un PC ayant accès au
   réseau : ouverture de l'Atelier, import addon, sauvegarde puis réouverture des
   courses/favoris, choix d'un marché AHledger et affichage d'un historique réel.
2. Faire un essai vocal à deux : salon, micro, écoute, jukebox et option de baisse
   du jukebox. Les modules audio sont inchangés mais cet environnement n'a pas
   permis de valider un appel réseau réel.
3. Vérifier la version actuellement publiée avant toute signature. Si 0.5.0 a
   déjà été utilisée, incrémenter la version et reconstruire avec la configuration
   publique du canal de mise à jour.
4. Suivre `distribution-native/PUBLIER-UNE-MISE-A-JOUR.md` pour la signature
   locale et la publication. La clé privée reste à son emplacement habituel ; elle
   ne fait partie d'aucun livrable. Conserver les anciens fichiers servis et
   publier le nouveau manifeste en dernier, après contrôle des empreintes.
5. Vérifier une mise à jour depuis 0.4.1, y compris la présence/restauration de
   `taverne-update-helper.exe`, et une installation depuis le nouveau ZIP.

Les tests réseau filtrés ne doivent pas être présentés comme réussis. Le prix
web réel et les appels vocaux restent à confirmer sur un poste connecté avant
une diffusion à tous les compagnons.

## Reconstruction locale

Depuis `rust-native`, dans PowerShell :

```powershell
.\Construire.ps1 -Offline `
  -ServerUrl https://taverne-native.esportdessacres.fr `
  -UpdateUrl https://taverne-native.esportdessacres.fr/updates/native.json `
  -UpdatePublicKeyFile distribution-native/public-key.txt
```

Retirer `-Offline` uniquement si une dépendance doit être téléchargée. Le script
embarque l'assistant de mise à jour dans le client et fournit aussi sa copie
externe dans le paquet. Il ne signe ni ne publie la mise à jour.
