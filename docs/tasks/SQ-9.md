---
id: SQ-9
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-9-rauc
base: main
depends: [SQ-4]
agent: implementer
complexity: high
review: [reviewer, security-auditor]
skills: [luckfox-bsp, docker-builds]
mutation: false
status: todo
---

# SQ-9 — Mise à jour RAUC A/B

## Contexte
Les mises à jour arrivent par le réseau, sans câble. Un appareil de chevet ne doit jamais
rester sans système capable de démarrer. RAUC fonctionne ainsi :

- il installe un bundle signé dans l'emplacement inactif ;
- il bascule au redémarrage ;
- il revient à l'ancien emplacement si le nouveau ne démarre pas.

L'eMMC a déjà ses emplacements A et B, et `/data` (SQ-4).

## Contrat
- Disposition de l'eMMC, emplacements A/B, `/data` : `../software/systeme.md`.
- Critère « appli en vie » qui permet de marquer un emplacement comme bon :
  `../software/architecture.md` (fixé par SQ-1).

## Travail attendu
1. Ajouter RAUC à l'image : `system.conf`, emplacements A et B, keyring.
2. Brancher RAUC sur l'U-Boot du SDK :
   - ordre de démarrage et compteur d'essais dans l'environnement U-Boot ;
   - le compteur baisse à chaque démarrage ;
   - à zéro, U-Boot démarre l'autre emplacement.
3. Écrire un service qui marque l'emplacement comme bon une fois l'appli démarrée et en vie.
   Le simple démarrage du noyau ne suffit pas.
4. Faire produire les bundles signés par `bin/build`.
   - La clé de développement est générée dans le scratch et n'est jamais versionnée.
   - La clé de production reste chez l'humain. La procédure de signature est documentée dans
     `../software/systeme.md`.
5. Télécharger en tâche de fond depuis une URL configurée, sans bloquer l'UI. Installer en
   flux si la version de RAUC le permet. La signature est vérifiée avant toute écriture.
6. Conserver `/data` d'une mise à jour à l'autre. Prévoir un hook versionné pour migrer son
   format.

## Hors périmètre
- Le serveur de mise à jour, l'écran de mise à jour dans les Réglages, les mises à jour
  delta.

## Critères de fin
- `bin/build .wt/SQ-9-calaos-squeeze` produit un bundle signé avec la clé de développement.
- Contrôles sur l'hôte : un bundle non signé, ou signé par une autre clé, est refusé à la
  vérification. La configuration RAUC est cohérente avec la table de partitions.
- Points de sécurité, relus par security-auditor :
  - aucune installation sans signature valide ;
  - aucune clé privée dans le dépôt ni dans l'image ;
  - téléchargement en HTTPS avec vérification du certificat ;
  - aucune URL ni nom de fichier injecté dans une commande shell ;
  - le service de mise à jour tourne avec le minimum de droits que RAUC permet.
- Validation sur carte, par l'humain (état « en attente » au board). Le protocole, écrit dans la PR, vérifie :
  - installation de A vers B, redémarrage sur B, marquage comme bon ;
  - un bundle volontairement cassé (appli qui ne démarre pas) : retour automatique sur A
    après N essais ;
  - une coupure d'alimentation pendant l'écriture : l'ancien système démarre.

## Tests attendus
- Sur l'hôte, `rauc info` ou la vérification de signature est lancée en conteneur sur des
  bundles valides, non signés et mal signés.
- Contrôle de `system.conf` face à la table de partitions de SQ-4.
- Commande : `bin/test .wt/SQ-9-calaos-squeeze`.

## Références
- `../software/systeme.md`, `../software/architecture.md`
- Documentation RAUC : https://rauc.readthedocs.io/
- SDK Luckfox Pico (U-Boot) : https://github.com/LuckfoxTECH/luckfox-pico
- Skills `luckfox-bsp` et `docker-builds`
