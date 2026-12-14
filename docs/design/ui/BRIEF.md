# Brief : UI du radio-réveil Calaos Squeeze

## But
Interface tactile d'un radio-réveil réseau, successeur de la Squeezebox Radio, client de
Lyrion Music Server (LMS). Posé sur une table de nuit ou dans une cuisine. Il doit donner
l'impression d'un appareil de 2026 : sobre, lisible, fluide.

## Utilisateurs et situations
- Au lit, à 50 cm, parfois dans le noir et à moitié réveillé : lire l'heure, couper ou
  repousser un réveil, lancer une radio favorite.
- Debout, à 1 ou 2 m : lire l'heure et le titre en cours d'un coup d'œil.
- Une seule main, doigt entier, pas de stylet.

## Écran et commandes physiques
- Écran carré 4″, 720×720 px, environ 255 ppp, tactile capacitif. Maquettes dans un cadre
  de 720×720 px CSS, à l'échelle 1.
- Cible tactile minimale : 88 px (9 mm). Texte courant : 28 px minimum. Les 44 px par défaut
  de la skill ne s'appliquent pas à cette densité.
- Molette : volume, clic = pause. Bouton veille. Barre snooze sur le dessus. L'écran n'a
  donc pas besoin de curseur de volume permanent, seulement d'un retour visuel quand la
  molette tourne.

## Écrans
1. Horloge / veille : heure, date, prochain réveil, titre en cours si lecture. Mode nuit
   très sombre piloté par le capteur de luminosité.
2. Lecture en cours : pochette, titre, artiste, album, progression, précédent / lecture /
   suivant, accès à la file d'attente et au menu.
3. File d'attente.
4. Parcourir : menus fournis par LMS (bibliothèque, radios, favoris, services), listes
   longues avec pochettes.
5. Réveils : liste, activation, édition de l'heure et des jours.
6. Réglages : réseau, serveur, luminosité, mise à jour.
7. Réveil qui sonne : arrêter, snooze.

## Parcours prioritaires
- Voir l'heure → voir ce qui joue → mettre en pause.
- Lancer un favori en trois touches au plus depuis l'horloge.
- Régler un réveil pour demain.

## Style
Référence : `ref/style-reference-800x480.png` (écran de lecture en paysage). À garder :
- fond plein écran tiré de la pochette, flouté et assombri, avec un léger vignettage ;
- pochette nette avec ombre portée ;
- texte blanc, graisse fine pour artiste et album, plus forte pour le titre, centré ;
- pictogrammes blancs pleins, bouton lecture dans un disque translucide ;
- barre de progression en forme d'onde, avec repli sur une barre simple (LMS ne fournit pas
  la forme d'onde en standard).
À adapter : la référence est en 800×480 paysage, l'écran est carré.

Il n'y a pas de thème de projet existant : le kit est à tirer de cette référence. Police à
choisir, sous licence libre ; les maquettes utilisent une pile de polices locales, sans
dépendance réseau.

## Contraintes de rendu
Rendu logiciel sur un Cortex-A7 sans GPU (Slint ou LVGL sous Linux). Conséquences pour le
design :
- le flou du fond est calculé une fois par morceau, jamais en direct ;
- pas de panneau translucide ou flouté qui se déplace (pas de verre dépoli animé) ;
- pendant un mouvement, uniquement des surfaces opaques qui glissent ;
- pas de zoom ni de rotation animés de la pochette ;
- animations permises : glissement de pages entières, fondus courts, petites zones.
Les maquettes peuvent utiliser `filter: blur()` pour simuler le fond pré-calculé, mais aucune
variante ne doit dépendre d'un flou vivant.

## Autres contraintes
- Français et anglais ; libellés 30 % plus longs tenus.
- Titres longs : deux lignes puis troncature, pas de défilement automatique permanent.
- Contraste AA sur le fond flouté, quelle que soit la pochette (claire ou sombre).
- Pochette absente : état prévu.
