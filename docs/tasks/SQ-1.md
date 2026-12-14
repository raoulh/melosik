---
id: SQ-1
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-1-contrat-logiciel
base: main
depends: []
agent: implementer
complexity: medium
review: [reviewer]
skills: [slint-ui, lms-client, luckfox-bsp]
mutation: false
status: todo
---

# SQ-1 — Contrat logiciel : processus, IPC, langage

## Contexte
Il n'y a encore aucun code. Les tâches logicielles qui suivent ont toutes besoin du même
découpage en processus, du même mécanisme d'échange et d'un langage fixé avant la première
ligne. Elles sont : chaîne de build, banc Slint, client LMS, UI, réveil local, audio.

Le contrat doit tenir sur deux cartes :

- le prototype, Luckfox Pico Ultra W : RV1106G3, un cœur A7, 256 Mo ;
- la cible probable, Lyra Ultra W : RK3506B, trois cœurs, 512 Mo.

L'agent prépare la décision. L'humain tranche le langage de l'appli (Rust ou C++ pour Slint) et
le mécanisme d'IPC, et sa décision est consignée dans `docs/DECISIONS.md`.

## Contrat
Pile retenue, en extrait (version complète : `../software/README.md` et
`../concept/index.html`, section « Logiciel ») :

- UI en Slint sur LinuxKMS, en rendu logiciel, sans compositeur.
- Client LMS en JSON-RPC, avec abonnement Cometd pour l'état en temps réel, et menus fournis
  par le serveur (SlimBrowse).
- Lecteur : squeezelite upstream sur ALSA. L'égalisation est d'abord logicielle (CamillaDSP),
  avant le DSP de l'ampli.
- Réveils gérés par LMS, doublés d'un réveil local sur la RTC avec une sonnerie embarquée.
- Système : Buildroot sur le noyau du SDK Luckfox, rootfs en lecture seule, partition de
  données séparée, mises à jour RAUC A/B.

Règles de rendu sans GPU : `../design/ui/SPEC.md`, section 5.

## Travail attendu
1. Écrire `docs/software/architecture.md`, qui remplace l'ébauche. Le document couvre :
   - les processus, avec pour chacun son rôle, son langage, qui le lance et ce qui se passe
     s'il meurt ;
   - les frontières : ce qui reste dans le processus UI et ce qui en sort (squeezelite,
     réveil local, jauge batterie INA219, capteur de lumière, commandes physiques, mise à
     jour) ;
   - le mécanisme d'IPC (bibliothèque dans le même processus, socket Unix avec messages JSON,
     D-Bus…) et la liste des messages avec leurs champs ;
   - le modèle de fils : le fil UI ne fait jamais d'appel réseau ni d'entrée/sortie
     bloquante. Le document dit où tournent le client LMS, le décodage des pochettes et le
     calcul du flou ;
   - les données persistantes sur `/data` (réglages, réveils locaux, cache des pochettes) :
     format et emplacement ;
   - les entrées physiques telles que l'appli les voit (evdev, I2C, sysfs) : encodeur,
     barre snooze, bouton veille, capteur de lumière ;
   - le partage de la sortie audio entre squeezelite et la sonnerie locale : qui ouvre le
     périphérique ALSA, et quand ;
   - la journalisation et les mesures (temps de démarrage, images par seconde).
2. Comparer Rust et C++ pour Slint sur ces cibles, en une page au plus dans le même document.
   Critères :
   - maturité de l'API ;
   - plateforme personnalisée et rendu logiciel ;
   - compilation croisée avec la chaîne du SDK Luckfox ;
   - taille du binaire ;
   - tests sur l'hôte ;
   - bibliothèques HTTP, Cometd et JSON ;
   - licence.

   Un point est à vérifier, pas à supposer : la chaîne Buildroot du SDK RV1106 serait en
   uClibc, et Rust n'y aurait alors qu'une cible de niveau 3.
3. Proposer l'arborescence de `src/` (appli, client LMS, réveil, arbre externe Buildroot,
   overlays DT) et mettre à jour `../../src/README.md`.
4. Dans la description de la PR, poser à l'humain des questions fermées sur le langage et
   l'IPC. Après sa réponse, inscrire les décisions dans `docs/DECISIONS.md` : date, choix,
   raison.

## Hors périmètre
- Code, conteneurs, et toute modification de `bin/` : c'est SQ-2.
- Le format exact des requêtes LMS (SQ-6) et la logique du réveil (SQ-8). Le contrat fixe
  les frontières, pas les implémentations.
- Le choix de l'ampli (SQ-13).

## Critères de fin
- `docs/software/architecture.md` couvre les points 1 et 2, et chaque choix a sa raison en
  une ligne.
- `src/README.md` décrit l'arborescence retenue.
- Le langage et l'IPC sont tranchés par l'humain et inscrits dans `docs/DECISIONS.md`.
- Les fiches SQ-2, SQ-6, SQ-7 et SQ-8 restent cohérentes avec le contrat. Sinon, les écarts
  sont listés dans POINTS REMONTÉS.

## Tests attendus
Pas de code dans cette tâche. `bin/test .wt/SQ-1-calaos-squeeze` doit rester vert (contrôles
de `hw/` et de la page concept).

## Références
- `../software/README.md`, `../software/architecture.md` (ébauche), `../software/lms.md`,
  `../software/audio.md`, `../software/reveil.md`, `../software/systeme.md`
- `../design/ui/SPEC.md`
- `../concept/index.html`, sections « Quel CPU » et « Logiciel »
- Slint, backends et rendus :
  https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
