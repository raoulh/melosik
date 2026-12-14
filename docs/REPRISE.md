# Reprise : prototype A

État au 2026-12-14.

## Où en est le projet
- Concept validé : page [concept/index.html](concept/index.html), publiée en artifact.
- UI maquettée et validée sur 60 écrans : [design/ui/SPEC.md](design/ui/SPEC.md).
- Boîtier A coté à l'échelle par `hw/boitier-a/plan.py` ; pièces choisies, sauf l'ampli.
- Aucun code, aucune pièce commandée en dehors de la Luckfox Pico Ultra W, déjà en main.

## En attente de l'humain
- SQ-13 : choix de l'ampli (Amp4 proposé ; AMP Pro dès 9 V ; Louder moins cher).
- SQ-14 : commande, d'après [hardware/nomenclature.md](hardware/nomenclature.md).
- SQ-1, à son merge : langage de l'application (Rust ou C++) et IPC.

## Prochaines tâches lançables
SQ-1, SQ-10, SQ-11, SQ-12 et SQ-16 n'ont aucune dépendance et ne touchent pas les mêmes fichiers.

## Points de vigilance
- Les agents n'ont pas la carte : tout essai sur matériel est un protocole rendu à l'humain (⏸).
- Pas encore de dépôt distant : branches locales, merge en ff-only par l'agent merger.
- `docs/concept/index.html` : blocs `plan-a` générés, page publiée seulement à la demande.
