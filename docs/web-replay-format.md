# Format de la piste du replay web (`PSWR` v1)

Une piste par round (`rNN.pswr`), du début du freeze au début du freeze suivant (ou à la fin du match) : un lecteur charge le round demandé sans télécharger le match entier. Les événements (kills, bombe, grenades) sont dans `match.json`.

```text
en-tête (24 o) : "PSWR" | u16 version=1 | u16 every | u16 tick_rate | u16 players
               | u32 first_tick | u32 samples | u32 réservé
échantillons   : samples × players × 14 o
                 i16 x | i16 y | i16 z | u16 yaw | i8 pitch | u8 vie | u8 armure | u8 arme | u8 flags | u8 réservé
```

- Petit-boutiste. L'échantillon `s` correspond au tick `first_tick + s × every`. La colonne `p` est le joueur `pid = p` de `match.json`.
- Positions : unités du jeu (1 m = 39,37 u), arrondies à l'unité (erreur ≤ 0,5 u = 1,3 cm). Y vers le haut ; le plan 2D utilise X et Z, comme les plans SVG du site.
- `yaw` : 1/65536 de tour, `yaw_deg = v × 360 / 65536` (positif = à gauche) ; `pitch` en degrés.
- `arme` : indice dans `match.json` `weapons[]`, 255 = aucune.
- `flags` : 1 présent, 2 vivant, 4 accroupi, 8 au sol, 16 aveuglé (alpha > 0,5), 32 porte la bombe, 64 plante, 128 désamorce.
- Téléportation : si un joueur se déplace de plus de `TELEPORT_UNITS` = 64 u entre deux échantillons (spawn d'un nouveau round), le lecteur ne l'interpole pas.

## Fréquence et fidélité (mesurées)

`every = 4` (32 Hz à 128 ticks/s). Erreur de l'interpolation linéaire par rapport à la position réelle à chaque tick, sur le match de référence `de_foundry-s7` (1 087 773 points, joueurs vivants, téléportations exclues) :

| p50 | p99 | max |
|---|---|---|
| 0,000 u | 0,181 u | 12,1 u (chutes) |

Tolérances vérifiées par `track_interpolation_error` : p99 < 2 u, max < 16 u. Une largeur de joueur fait 32 u.

Taille : 14 o × 10 joueurs × 32 Hz ≈ 4,4 Ko/s brut, ~0,8 Ko/s après gzip (nginx). Match de 28 rounds : 6,7 Mo bruts, 1,17 Mo gzip.
