---
name: rust-app
description: Utiliser pour écrire, relire, builder ou tester le code Rust de l'appli Calaos Squeeze (workspace Cargo de src/app/, crates sans entrée/sortie, adaptateurs derrière des traits avec leurs faux, config du matériel, fils UI/réseau/audio, erreurs, journaux, couverture bloquante, mutants, licences, builds croisés x86_64, aarch64 et armv7).
---

# Appli Rust : règles et pièges

Principe : l'appli est portable sur tout Linux (D-15) et entièrement testée en CI (D-18). Ce
qui ne se prouve pas sur l'hôte est livré avec un protocole de validation sur carte pour
l'humain. Les agents n'ont pas la carte.

Références : [architecture.md](../../../docs/software/architecture.md) (exigences, crates
proposées, config, fils, tests ; contrat après SQ-1), [DECISIONS.md](../../../docs/DECISIONS.md)
(D-14 à D-18). Skills voisines : slint-ui (UI), lms-client (SlimProto, LMS), luckfox-bsp (image).

## Build et outils

- Workspace Cargo dans `src/app/`. Cargo ne se lance jamais sur l'hôte : seulement par
  `bin/build` et `bin/test`, dans le conteneur du projet (Rust stable épinglé). Commandes
  exactes fixées par SQ-2.
- Une dépendance nouvelle se justifie dans la PR : licence, maturité, support armv7, taille.
  Les licences doivent rester compatibles avec celle de Slint retenue par SQ-1.
- Avant d'écrire du code qui utilise une bibliothèque, lire sa doc pour la version épinglée
  (Context7 ou docs.rs), pas de mémoire.

## Règles de code

- **Logique sans entrée/sortie.** Protocoles, machines à états, config, réveil, calcul
  d'échelle : fonctions pures ou structures pilotées par des messages. Pas de socket, de
  fichier, d'horloge système ni de fil dans ces crates.
- **Entrées/sorties derrière des traits**, avec un faux pour chacun : réseau, sortie audio
  (ALSA, mémoire, fichier), commandes (evdev, ligne GPIO, clavier), sysfs, RTC, horloge. Les
  adaptateurs Linux restent minces : ce qui reste dedans n'est testé que sur carte.
- **Rien de propre à une carte dans le code.** Aucun chemin `/dev` ou `/sys`, numéro de GPIO,
  nom de carte son ou code de touche en dur : tout vient de la config ou des options de
  lancement. Une section absente désactive la fonction ; un périphérique absent la désactive et
  le journalise ; une config mal formée arrête l'appli avec un message qui nomme la clé.
- **Fil UI jamais bloqué** : pas de réseau, de disque ni de décodage dessus. L'état lui arrive
  par messages postés dans la boucle Slint.
- **Fil audio jamais bloqué par le réseau ni par l'UI** : il lit un tampon ; pas d'allocation
  ni de verrou disputé dans sa boucle. Un trou de son est plus grave qu'une image perdue.
- **Pas d'attente active**, pas de sondage serré : un seul cœur A7 sur le RV1106.
- **Pas d'`unwrap` ni d'`expect` hors des tests**, sauf invariant prouvé localement et écrit
  en commentaire sur la ligne. Pas de `panic!` sur une donnée venue du réseau, d'un fichier ou
  de la config.
- **Erreurs typées** par crate (une énumération par domaine) ; le binaire les agrège et les
  journalise. Une erreur réseau mène à une reconnexion, pas à un arrêt.
- **Journaux** structurés, niveaux respectés, débit borné : rien par image ni par trame audio.
  Sur la carte, ils vont en RAM ou sur la partition data, jamais sur le rootfs.
- Commentaires en anglais, le pourquoi et les pièges seulement ; décisions dans `docs/`.

## Tests

| Niveau | Contenu |
|---|---|
| Unitaires | chaque crate de logique : cas nominaux, limites, données corrompues |
| Adaptateurs | sysfs simulé dans un dossier temporaire, faux evdev, GPIO et sortie audio |
| Intégration | LMS en conteneur : le lecteur joue vers une sortie fichier comparée à une référence ; le contrôleur suit l'état ; squeezelite de référence pour la synchro |
| UI | captures sans écran à plusieurs tailles (skill slint-ui) |
| Carte | protocoles exécutés par l'humain, hors CI |

- Horloge injectée partout où le temps compte : réveil, reconnexion, synchro. Aucun test ne
  dort ni ne dépend de l'heure réelle.
- Tests déterministes : pas de port fixe partagé, pas d'ordre implicite entre tests, données
  dans un dossier temporaire.
- Couverture mesurée sur tout le workspace, **bloquante** (proposé : 90 % des lignes, puis
  jamais en baisse ; seuil fixé par SQ-1). Outil proposé : cargo-llvm-cov (options
  `--workspace`, `--fail-under-lines`, `--ignore-filename-regex`, vérifiées sur sa doc ;
  commande exacte fixée par SQ-2). Chaque exclusion est listée une par une, avec sa raison.
- Mutants sur les crates de logique (`slimproto`, état du lecteur, `lms-client`,
  `squeeze-alarm`) ; outil proposé cargo-mutants, commande exacte fixée par SQ-2. Un mutant
  survivant demande un test ou une justification.
- Licences et avis de sécurité des dépendances en CI ; outil proposé cargo-deny, commande
  exacte fixée par SQ-2.
- Builds croisés en CI : x86_64, aarch64 et armv7 hard-float, cibles Rust standard. La CI
  distante n'appelle que `bin/` : un vert local vaut un vert en CI (SQ-23).

## Pièges

- **uClibc** : la chaîne du SDK RV1106 serait en uClibc (à vérifier), cible Rust de niveau 3
  sans bibliothèque standard précompilée. Proposé : glibc ou musl construite par Buildroot
  (SQ-2, SQ-4). Ne pas contourner dans une tâche.
- **256 Mo de RAM** : tampons audio et caches bornés et dimensionnés ; pas de copie pleine
  image par trame ; vérifier la taille du binaire en release (polices embarquées comprises).
- **Un seul cœur** : un fil de travail de plus n'accélère rien ; il ajoute des changements de
  contexte. Préférer l'asynchrone pour le réseau.
- **Rootfs en lecture seule** : n'écrire que dans le dossier de données donné par la config
  (partition data, `$XDG_DATA_HOME` sur un bureau). Écriture atomique (fichier temporaire puis
  renommage) : une coupure secteur ne doit corrompre aucun état.
- **Réveil** : la sonnerie locale doit partir sans réseau, sans LMS et sur batterie. Tout
  changement qui touche au réveil ou au moteur audio le reteste.
