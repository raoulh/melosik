# src/

Le code du projet. Rien n'existe encore : l'organisation ci-dessous est proposée et sera
fixée par la tâche SQ-1 (contrat logiciel), puis SQ-2 (chaîne Rust) et SQ-4 (système).

```
src/
├── app/        workspace Cargo de l'appli : lecteur LMS, contrôleur, UI Slint,
│               commandes physiques, réveil local ; exemples de config
├── system/     arbre externe Buildroot : defconfigs, paquet de l'appli, config de la
│               carte, overlays de rootfs, device trees, configuration RAUC
└── tools/      outils de développement éventuels (banc Slint, captures, fixtures LMS)
```

- `app/` : Rust (D-14), portable sur tout Linux (D-15). Les crates proposées sont dans
  [architecture.md](../docs/software/architecture.md#découpage-proposé-en-crates) ; SQ-1 les
  tranche. Rien de propre à Rockchip ni à une carte : pas de chemin `/dev`, de numéro de GPIO
  ni de nom de carte son écrit dans le code. Tout se teste sur l'hôte et en CI, sans carte.
- Configs : un exemple pour un bureau (fenêtre, sortie audio par défaut, clavier) dans `app/`,
  et la config de la Pico Ultra W dans `system/`, posée dans `/etc/calaos-squeeze/` par
  l'image. Emplacements exacts fixés par SQ-1 et SQ-22.
- `system/` : le seul endroit propre à Rockchip. Se build en conteneur seulement. Le noyau et
  U-Boot viennent du SDK Luckfox.
- Le matériel (boîtier, plans, nomenclature) est dans [../hw/](../hw/), pas ici.

Documentation : [../docs/software/](../docs/software/README.md).
