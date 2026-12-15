# Décisions

Une entrée par décision, la plus récente en haut. « Proposé » : direction retenue, pas encore
confirmée par un essai ou par l'humain. Les choix de l'interface sont dans
[design/ui/DECISIONS.md](design/ui/DECISIONS.md).

## D-21 — Licence GPL-3.0-or-later (2026-12-15) : décidé
Tout le dépôt est sous GPL-3.0-or-later (`LICENSE`). Raison : Slint n'est utilisable sans
licence commerciale sur l'embarqué que sous GPLv3, sa licence libre de redevances excluant
l'embarqué ; squeezelite, lecteur de référence, est aussi sous GPLv3. Les dépendances doivent
être compatibles ; la CI le vérifie (SQ-2).

## D-20 — Langue du projet : anglais (2026-12-15) : décidé
Code, docs, fiches, board, skills et agents sont en anglais. La page concept, les maquettes
HTML et le texte des générateurs de `hw/` passent en anglais dans une tâche à part. Les
échanges avec l'humain restent en français. Raison : projet publié sur GitHub, ouvert aux
contributions.

## D-19 — Nom Melosik, dépôt github.com/raoulh/melosik (2026-12-15) : décidé
Le projet s'appelle Melosik ; il est publié sur GitHub, dépôt public `raoulh/melosik`, logo
dans `logo/`. Identifiants : crates `melosik-*`, binaire `melosik`, config dans `/etc/melosik/`
et `$XDG_CONFIG_HOME/melosik/`, worktrees `.wt/SQ-<n>-melosik`. Les tâches gardent le préfixe
SQ ; le dossier local garde son nom tant que l'humain ne le renomme pas. Raison : choix de
l'humain.

## D-18 — Tout le code de l'appli est testé en CI (2026-12-15) : décidé
Chaque changement passe une CI bloquante : format, lint sans avertissement, tests unitaires et
d'intégration, couverture mesurée avec un seuil bloquant, builds croisés. Le code qui touche le
matériel se réduit à des adaptateurs minces derrière des traits, testés avec des faux ; ce qui ne
se prouve que sur la carte a un protocole de validation. La CI distante lance les mêmes
commandes que `bin/verify`, dans la même image de conteneur. Raison : demandé par l'humain.
Seuil de couverture : SQ-1. Forge : GitHub (D-19) ; CI distante : SQ-23.

## D-17 — L'appli remplace squeezelite et Jive (2026-12-15) : décidé
Une seule appli tient les deux rôles de SqueezePlay sur la Squeezebox Radio. Comme lecteur
LMS, elle gère SlimProto, le flux, le décodage, la sortie audio et la synchro. Comme
contrôleur, elle gère l'UI, Cometd, JSON-RPC et SlimBrowse. squeezelite et CamillaDSP ne sont
plus prévus dans l'image : squeezelite reste seulement le lecteur de référence des tests, et la
place de l'égalisation se tranche dans SQ-1. Raison : demandé par l'humain. Un seul
processus partage aussi le cœur unique du RV1106, et la sortie audio avec la sonnerie locale.
Conséquence : la raison « squeezelite tourne tel quel » de D-1 tombe, et le lecteur est à
écrire (SQ-20, SQ-21).

## D-16 — UI adaptable à la taille de l'écran (2026-12-15) : décidé
L'UI tire ses dimensions de la taille et de la densité de l'écran, et choisit une disposition
selon sa forme. Le 720×720 de la SPEC est la première disposition et la seule implémentée pour
l'instant. Le bandeau 1280×400 du boîtier B, ou un autre format, s'ajoute comme une nouvelle
disposition, sans toucher aux modèles ni à la logique. Aucune taille en pixels n'est écrite
hors des tokens du thème. Raison : demandé par l'humain.

## D-15 — Appli portable sur tout Linux, matériel configuré (2026-12-15) : décidé
L'appli ne dépend ni de Rockchip ni de Luckfox. Elle compile et tourne sur tout Linux
(x86_64, aarch64, armv7), en plein écran KMS sur la carte ou dans une fenêtre sur un bureau.
Le spécifique à une carte se règle par un fichier de config et des options de lancement, sans
recompiler : lignes GPIO ou périphériques d'entrée des commandes, rétroéclairage, capteur de
lumière, jauge, RTC, sortie ALSA, écran. Une fonction absente de la config est désactivée.
Le spécifique Rockchip reste dans `src/system/` (Buildroot, device tree). Raison : demandé par
l'humain ; une seule base pour le prototype, la Lyra, un RK3566 et un poste de développement.

## D-14 — Appli en Rust (2026-12-15) : décidé
Raison : demandé par l'humain. Slint est natif en Rust. La chaîne uClibc du SDK RV1106 n'est
pas une cible Rust courante : la chaîne de l'image se choisit dans SQ-2 et SQ-4 (glibc ou musl
proposés).

## D-13 — Organisation du dépôt (2026-12-14) : décidé
Mono-dépôt. Board, fiches, règles et décisions dans `docs/` ; matériel dans `hw/` ; code dans
`src/` ; outils dans `bin/`. Pilotage par `claude --agent orchestrator` et agents typés.
Raison : demandé par l'humain ; un seul chantier, pas de dossier `pilot/`.
SQ-2 (build de `src/`) et SQ-10 (génération CAO) peuvent étendre `bin/` dans leur périmètre ;
toute autre modification de `bin/` passe par `docs/PROPOSALS.md`.

## D-12 — Réveil de secours local (2026-12) : décidé
Les réveils sont gérés par LMS et doublés d'un réveil local sur la RTC, avec une sonnerie
embarquée, quand le serveur ou le réseau ne répond pas. Raison : un radio-réveil qui ne sonne
pas pendant une panne réseau ou secteur est inutilisable. Voir [software/reveil.md](software/reveil.md).

## D-11 — Système (2026-12) : proposé
Buildroot sur le noyau du SDK Luckfox, rootfs en lecture seule, partition de données, mise à jour
RAUC en A/B. Raison : démarrage rapide, image reproductible, retour arrière automatique.

## D-10 — Commandes du boîtier A (2026-12) : décidé
Molette Bourns PEC11R 24 crans avec bouton aluminium Ø35 (Audiophonics 12121 et 18638), barre
snooze articulée sur deux Omron D2F-01F, bouton veille Omron B3F-4055 et capuchon B32-1610.
Toutes au-dessus du compartiment électronique. Raison : la chambre n'est percée que pour les fils
du haut-parleur. Voir [hardware/commandes.md](hardware/commandes.md).

## D-9 — Boîtier A en premier (2026-12) : décidé
210 × 120 × 125 mm, façade inclinée de 9°, chambre close d'environ 1,1 L net avec radiateur
passif à gauche, tiroir électronique à trois étages amovible par l'arrière à droite. Profondeur
portée de 100 à 125 mm : à 100, l'aimant du haut-parleur touchait le radiateur passif. Raison : le
plus simple à imprimer et à accorder. B et C attendent. Voir [hardware/boitier-a.md](hardware/boitier-a.md).

## D-8 — Haut-parleur et radiateur passif (2026-12) : décidé
Dayton RS100-4 (le ND91-4 prévu est épuisé ; le TCP115-4 s'arrête à 5 kHz) et radiateur passif
Dayton DMA105-PR. Raison : large bande jusqu'à 20 kHz, en stock chez Audiophonics ; le radiateur
descend l'accord vers 70 Hz (estimé, SQ-11) contre 130 Hz en clos.

## D-7 — Alimentation sur batterie 3S (2026-12) : proposé
UPS Module 3S (Waveshare, ou le même chez LAFVIN) et trois 18650 : 5 V régulés pour la carte et
l'écran, 9 à 12,6 V pour l'ampli, bascule sans coupure, jauge INA219. Le PoE seulement dans une
version sans batterie. Raison : un ampli sous 5 V plafonne vers 3 W sous 4 Ω.

## D-6 — Ampli (2026-12) : proposé, à trancher dans SQ-13
HiFiBerry Amp4 (TAS5756M, pilote pcm512x éprouvé). Alternatives : Innomaker AMP Pro (dès 9 V,
pilote à porter, 48 kHz max), Louder Raspberry HAT (TAS5805M, moins chère, hors de France).
Voir [hardware/audio.md](hardware/audio.md).

## D-5 — Interface (2026-12) : décidé
Style fond pochette flouté et texte blanc, Cantarell, cibles de 88 px, mode nuit en trois
couleurs, règles de rendu sans GPU. Détail : [design/ui/SPEC.md](design/ui/SPEC.md).

## D-4 — Écran du prototype (2026-12) : décidé
Luckfox LF40-720720-ARK, IPS 4″ 720×720 en RGB parallèle, tactile GT911. La Lyra Ultra W n'a que
du DSI : un écran DSI est à trouver (SQ-12).

## D-3 — UI en Slint (2026-12) : proposé
Slint sur LinuxKMS en rendu logiciel, sans compositeur. Raison : même UI en rendu logiciel sur
RV1106 et RK3506, et en GPU sur RK3566 si besoin. À confirmer par le banc SQ-3 ; licence GPLv3
retenue par D-21. Depuis D-15, le backend Slint se choisit au lancement : linuxkms
sur la carte, winit sur un bureau.

## D-2 — Cartes Luckfox (2026-12) : décidé pour le prototype
Prototype sur Luckfox Pico Ultra W (RV1106G3, 256 Mo), cible probable Lyra Ultra W (RK3506B,
512 Mo), même format. Repli sur un module RK3566 si le banc donne moins de 40 i/s environ.

## D-1 — Linux sur Cortex-A7 plutôt qu'ESP32-P4 (2026-12) : décidé
Raison : squeezelite upstream tourne tel quel (codecs, synchro, gapless) ; RAM intégrée à la
puce ; sur P4, Slint comme LVGL rendent en logiciel dans la PSRAM, sans gain de fluidité.
Revue le 2026-12-15 : la raison squeezelite tombe avec D-17 ; les deux autres tiennent.
