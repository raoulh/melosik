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
skills: [slint-ui, rust-app, luckfox-bsp]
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

L'UI doit aussi s'adapter à la taille de l'écran (D-16). Les tokens sont multipliés par une
échelle calculée au lancement. En rendu logiciel, cela touche les polices : les glyphes
embarqués sont pré-rendus aux tailles des `.slint`. Le banc mesure ce que coûte chaque façon
de faire.

Le banc tourne sur l'image Luckfox d'origine, pour ne pas attendre l'image Buildroot (SQ-4).
À vérifier : si SQ-2 montre que le binaire ne peut pas tourner sur cette image (libc), le banc
attend SQ-4, et l'orchestrateur ajoute cette dépendance.

## Contrat
Règles de rendu sans GPU (`../design/ui/SPEC.md`, section 5) :

- le flou de fond est précalculé ;
- seules des surfaces opaques bougent ;
- pas de zoom ni de rotation animés de la pochette ;
- permis : glissement de page entière, fondus courts.

Seuil de décision : `../concept/index.html`, section « À trancher », point « La fluidité sans
GPU ». Échelle de l'UI et piège des polices : `../software/architecture.md`, section « UI
adaptable ».

## Travail attendu
1. Écrire une appli de banc dans le workspace de `src/app/`, à l'emplacement fixé par SQ-1,
   en rendu logiciel sur LinuxKMS. Vérifier d'abord que l'image Luckfox expose l'écran RGB en
   DRM (`/dev/dri/card0`). Si ce n'est pas le cas, passer par une plateforme Slint
   personnalisée dont le rendu logiciel écrit dans `/dev/fb0`, et le noter.
2. Prévoir des scènes, chacune lancée par une option de ligne de commande :
   - glissement d'une page pleine 720×720 vers la suivante (fond en image fixe et textes) ;
   - défilement d'une liste de 50 lignes de 100 px, avec des vignettes de pochettes déjà
     réduites ;
   - défilement d'une grille de pochettes sur 3 colonnes ;
   - horloge seule au repos, où la charge CPU attendue est faible.
3. Compter les images par seconde et le temps par image (moyenne et 95e centile). Écrire les
   résultats dans un fichier CSV et à la console, et relever la charge CPU pendant chaque
   scène.
4. Rejouer les mêmes scènes pendant qu'un décodage FLAC 44,1 kHz tourne vers un périphérique
   ALSA nul, pour mesurer l'effet du décodage sur un cœur unique. La charge vient d'un outil
   de décodage en ligne de commande, ou de squeezelite comme charge de référence. Elle sert
   au banc seulement, jamais au produit (D-17).
5. Polices et échelle. Mesurer deux variantes, avec la mémoire, la taille du binaire et le
   temps par image de chacune :
   - glyphes embarqués, avec les tailles des échelles prévues déclarées à la compilation ;
   - polices lues à l'exécution (fonction `software-renderer-systemfonts`).
6. Rendre aussi la scène horloge à une autre taille carrée (480×480 ou 1080×1080) avec la
   même échelle, en capture hors écran sur l'hôte, pour vérifier que rien n'est figé en
   pixels.
7. Écrire le protocole de mesure pour l'humain, dans la PR et dans `../software/ui.md`,
   section « Mesures » : copie du binaire, commandes, durée, ce qu'il faut rapporter.
8. Embarquer la police Cantarell, comme le demande la SPEC.

## Hors périmètre
- Les vrais écrans de la SPEC (SQ-7) et le client LMS (SQ-6).
- Toute optimisation du noyau ou de l'image.

## Critères de fin
- `bin/build` produit le banc pour l'hôte et pour armv7. Sur l'hôte, les scènes tournent sans
  erreur, en fenêtre 720×720 ou hors écran.
- Une capture de l'horloge existe en 720×720 et dans l'autre taille carrée, sans débordement.
- Validation sur carte, par l'humain (état ⏸ au board) :
  - les résultats du protocole sont reportés dans `../software/ui.md`, variantes de polices
    comprises ;
  - une proposition de décision est rédigée pour `docs/DECISIONS.md` : le RV1106 suffit, ou
    il faut passer au RK3566. Elle propose aussi la stratégie des polices. La décision reste à
    l'humain.

## Tests attendus
- Sur l'hôte, en mode hors écran, chaque scène tourne N images et produit un CSV bien formé.
- Le calcul de l'échelle à partir de la taille de l'écran a ses tests unitaires.
- Commande : `bin/test .wt/SQ-3-calaos-squeeze`.

## Références
- `../design/ui/SPEC.md`, `../software/ui.md`, `../software/architecture.md`,
  `../hardware/cpu-ecran.md`
- Slint, backends et rendus :
  https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- Slint, polices : page « Font Handling » du guide, https://docs.slint.dev/
- Écran RGB de la Pico Ultra : https://wiki.luckfox.com/Luckfox-Pico-Ultra/RGB-Screen
