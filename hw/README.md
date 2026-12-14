# hw/

Tout ce qui sert à fabriquer l'objet : plans, modèles du boîtier, études acoustiques. La
documentation (choix, cotes, sources, nomenclature) est dans
[docs/hardware/](../docs/hardware/README.md).

## Organisation

| Dossier | Contenu |
|---|---|
| `boitier-a/` | `plan.py` : plans cotés du boîtier A, à l'échelle, et contrôle des jeux |
| `vendor/` | modèles 3D et fiches des constructeurs, non versionnés : voir [vendor/README.md](vendor/README.md) |
| `cao/` | à venir : modèle paramétrique du boîtier, exports STEP et STL |
| `acoustique/` | à venir : simulation du haut-parleur et du radiateur passif dans la chambre |

## Repère

En mm. X de gauche à droite vu de face, Y de l'avant vers l'arrière, Z vers le haut. Origine
à l'arête basse de la façade, côté gauche. Le même repère sert à plan.py, à la CAO et aux
cotes de [docs/hardware/boitier-a.md](../docs/hardware/boitier-a.md).

## Conventions

- Une cote vient d'une fiche, d'un modèle 3D du constructeur ou d'une mesure. Sinon elle est
  marquée « à mesurer » dans docs/hardware et commentée dans le code.
- Jeu minimal de 1 mm entre deux pièces ; plan.py refuse moins.
- Les constantes de pièces (dimensions, positions) sont en tête de script, une pièce par
  dictionnaire, nommées comme dans la doc.
- Un fichier généré (planche SVG, STEP, STL) se régénère depuis le script : on ne le retouche
  pas à la main.

## plan.py

```
python3 hw/boitier-a/plan.py           # réécrit les planches de docs/concept/index.html
python3 hw/boitier-a/plan.py --check   # n'écrit rien ; échoue si un jeu < 1 mm ou si la page n'est pas à jour
```

Le script affiche les jeux entre pièces et les volumes de la chambre. Il réécrit les blocs
entre `<!-- plan-a:NOM:debut -->` et `<!-- plan-a:NOM:fin -->` de la page concept (`vue`,
`coupes`, `dessus`) : ne pas éditer ces blocs à la main.

`bin/test` lance `--check`.
