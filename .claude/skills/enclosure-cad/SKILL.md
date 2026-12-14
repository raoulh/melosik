---
name: enclosure-cad
description: Utiliser pour concevoir, modifier ou relire le boîtier imprimé de Calaos Squeeze et ses plans (hw/, plan.py, CAO paramétrique, exports STEP/STL), pour intégrer une nouvelle pièce ou reporter une mesure, et pour vérifier jeux et imprimabilité.
---

# Boîtier imprimé : règles et pièges

Principe : l'agent n'a ni la pièce ni l'imprimante. Toute cote vient d'une source citée ; ce
qui ne se prouve pas par le script ou la CAO part chez l'humain comme « à mesurer » ou « à
imprimer en éprouvette ».

## Repère et fichiers

- Repère en mm : X de gauche à droite vu de face, Y de l'avant vers l'arrière, Z vers le haut,
  origine à l'arête basse de la façade, côté gauche. Façade inclinée de 9° : la face avant est
  à Y = tan(9°) · Z. Ne pas changer de repère d'un fichier à l'autre.
- `hw/boitier-a/plan.py` : constantes des pièces en tête (un dictionnaire par pièce), jeux,
  planches SVG de `docs/concept/index.html`. Les blocs entre `<!-- plan-a:NOM:debut -->` et
  `<!-- plan-a:NOM:fin -->` sont générés : on change le script, jamais la page.
- `docs/hardware/*.md` : cotes, références et sources. Une cote change : script et doc dans le
  même commit.
- `hw/vendor/` : STEP et fiches des constructeurs, non versionnés ; leurs URL sont dans
  `hw/vendor/README.md`.

## D'où vient une cote

1. Fiche technique du constructeur (citer le document).
2. Modèle STEP du constructeur (mesurer la boîte englobante ou la face utile, citer le
   fichier).
3. Mesure humaine sur pièce reçue (citer la date).

Rien d'autre. Une photo de boutique, une annonce ou une « valeur courante » ne sont pas des
sources : la cote est alors prise par excès, commentée `# à mesurer` dans le script et listée
dans la section « À mesurer à réception » de `docs/hardware/boitier-a.md`. Les cotes encore
ouvertes y sont déjà : épaisseur de l'écran, longueur de sa nappe, dessous du module UPS,
jack et interrupteur, profondeur réelle du radiateur passif, AMP Pro, alésage du bouton.

## Jeux

- 1 mm au minimum entre deux pièces ; plan.py échoue en dessous. Un jeu calculé à 1,04 mm
  (dessous du Luckfox) est valable sur le papier, pas à l'impression : le signaler.
- Prendre la pièce à fond de course : radiateur passif à Xmax, barre snooze enfoncée.
- Les câbles prennent de la place : nappe de l'écran (rayon de courbure), fils I2S le long de
  la cloison, fiches et cosses. Les compter comme des pièces.
- Après toute modification : `python3 hw/boitier-a/plan.py` puis
  `python3 hw/boitier-a/plan.py --check` (ou `bin/test`), et relire la sortie des jeux.

## Imprimabilité

- Matière PETG ou ASA, parois de 3 mm (choix de la page concept).
- Chaque pièce tient sur un plateau de 256 × 256 mm ; une pièce plus grande se découpe avec
  un assemblage vissé ou à tenons.
- Porte-à-faux de 45° au plus sans support ; ponts courts. Orienter la pièce pour que la face
  vue (façade, dessus) ne porte pas de supports.
- Inserts M3 à chaud : diamètre et profondeur du trou selon la fiche de l'insert, une paroi
  d'au moins 2 mm autour.
- Les trous sortent plus petits à l'impression : majorer de 0,2 à 0,4 mm et le dire. Valeur
  exacte à caler sur une éprouvette imprimée par l'humain.
- Chambre acoustique étanche : joint EVA ou collage, pas de jour entre pièces ; seuls les fils
  du haut-parleur la traversent, par un trou rebouché.
- Pièces souples imprimées (languettes de la barre snooze, ressort lame) : épaisseur et
  longueur à valider sur éprouvette ; prévoir un paramètre par pièce.

## CAO paramétrique

Outil conseillé : CadQuery ou build123d (Python, export STEP et STL), dans un conteneur
`-u $(id -u):$(id -g)`. **Rien n'est installé à ce jour** : la première tâche CAO crée
l'image et l'entrée `bin/` correspondante, ou remonte `[outillage]`. Ne rien installer sur
l'hôte.

- Les constantes de pièces viennent d'un seul endroit (celles de plan.py, ou un module
  partagé que les deux importent) : jamais deux copies d'une même cote.
- Exports générés dans `hw/cao/build/`, non versionnés sauf release ; un STL par pièce
  imprimée, nommé `a-<piece>.stl` (`a-coque-avant`, `a-tiroir`, `a-fond-chambre`…).
- Assemblage : les modèles STEP des constructeurs placés dans le repère, pour un contrôle
  d'interférence.

## Ce que rend l'agent

Dans le scratch de la tâche et dans la description de la PR :

- les captures des planches ou des vues CAO touchées (rendu headless) ;
- la sortie des jeux, avant et après ;
- la liste des cotes non vérifiées utilisées, avec la valeur prise ;
- ce que l'humain doit mesurer ou imprimer en éprouvette, et ce qui en dépend.
