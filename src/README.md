# src/

Le code du projet. Rien n'existe encore : l'organisation ci-dessous est proposée et sera
fixée par la tâche SQ-1 (contrat logiciel), puis SQ-3 (système).

```
src/
├── app/        squeeze-app : UI Slint, client LMS, commandes physiques, réveil local
├── system/     arbre externe Buildroot : defconfigs, paquets, overlays de rootfs,
│               device trees et overlays, configuration RAUC
└── tools/      outils de développement éventuels (banc Slint, captures, fixtures LMS)
```

- `app/` : langage à trancher dans SQ-1 (Rust ou C++). Le client LMS et la logique du réveil
  se testent sur l'hôte, sans carte.
- `system/` : se build en conteneur seulement. Le noyau et U-Boot viennent du SDK Luckfox.
- Le matériel (boîtier, plans, nomenclature) est dans [../hw/](../hw/), pas ici.

Documentation : [../docs/software/](../docs/software/README.md).
