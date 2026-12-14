---
id: SQ-3
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-3-banc-slint
base: main
depends: [SQ-2]
agent: implementer
complexity: high
review: [reviewer]
skills: [slint-ui, luckfox-bsp]
mutation: false
status: todo
---

# SQ-3 — Banc d'essai Slint 720×720 sur la Pico Ultra W

## Contexte
Le RV1106G3 n'a qu'un cœur Cortex-A7 et pas de GPU. Le CPU rend l'UI et décode aussi l'audio.
Aucun banc public de Slint n'existe sur ces puces.

Avant d'écrire les écrans, il faut donc mesurer deux choses en 720×720 : le glissement d'une
page pleine, et le défilement d'une liste avec pochettes. En dessous d'environ 40 i/s, le
projet passe au RK3566, qui a un GPU Mali.

Le banc tourne sur l'image Luckfox d'origine, pour ne pas attendre l'image Buildroot (SQ-4).

## Contrat
Règles de rendu sans GPU (`../design/ui/SPEC.md`, section 5) :

- le flou de fond est précalculé ;
- seules des surfaces opaques bougent ;
- pas de zoom ni de rotation animés de la pochette ;
- permis : glissement de page entière, fondus courts.

Seuil de décision : `../concept/index.html`, section « À trancher », point « La fluidité sans
GPU ».

## Travail attendu
1. Écrire une appli de banc dans `src/`, à l'emplacement fixé par SQ-1, en rendu logiciel sur
   LinuxKMS. Vérifier d'abord que l'image Luckfox expose l'écran RGB en DRM
   (`/dev/dri/card0`). Si ce n'est pas le cas, passer par une plateforme Slint personnalisée
   dont le rendu logiciel écrit dans `/dev/fb0`, et le noter.
2. Prévoir des scènes, chacune lancée par une option de ligne de commande :
   - glissement d'une page pleine 720×720 vers la suivante (fond en image fixe et textes) ;
   - défilement d'une liste de 50 lignes de 100 px, avec des vignettes de pochettes déjà
     réduites ;
   - défilement d'une grille de pochettes sur 3 colonnes ;
   - horloge seule au repos, où la charge CPU attendue est faible.
3. Compter les images par seconde et le temps par image (moyenne et 95e centile). Écrire les
   résultats dans un fichier CSV et à la console, et relever la charge CPU pendant chaque
   scène.
4. Rejouer les mêmes scènes pendant que squeezelite décode du FLAC 44,1 kHz vers un
   périphérique ALSA nul. Le but est de mesurer l'effet du décodage sur un cœur unique.
5. Écrire le protocole de mesure pour l'humain, dans la PR et dans `../software/ui.md`,
   section « Mesures » : copie du binaire, commandes, durée, ce qu'il faut rapporter.
6. Embarquer la police Cantarell, comme le demande la SPEC.

## Hors périmètre
- Les vrais écrans de la SPEC (SQ-7) et le client LMS (SQ-6).
- Toute optimisation du noyau ou de l'image.

## Critères de fin
- `bin/build` produit le banc pour l'hôte et pour armhf. Sur l'hôte, les scènes tournent sans
  erreur, en fenêtre 720×720 ou hors écran.
- Validation sur carte, par l'humain (état « en attente » au board) :
  - les résultats du protocole sont reportés dans `../software/ui.md` ;
  - une proposition de décision est rédigée pour `docs/DECISIONS.md` : le RV1106 suffit, ou
    il faut passer au RK3566. La décision reste à l'humain.

## Tests attendus
- Sur l'hôte, en mode hors écran, chaque scène tourne N images et produit un CSV bien formé.
- Commande : `bin/test .wt/SQ-3-calaos-squeeze`.

## Références
- `../design/ui/SPEC.md`, `../software/ui.md`, `../hardware/cpu-ecran.md`
- Slint, backends et rendus :
  https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- Écran RGB de la Pico Ultra : https://wiki.luckfox.com/Luckfox-Pico-Ultra/RGB-Screen
