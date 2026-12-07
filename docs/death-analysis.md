# Analyse des causes de mort (DCA) et interférences (TIS)

Module `crates/ps-analytics/src/tactics.rs`.

## Causes de mort

Chaque mort par un adversaire reçoit **tous** les facteurs dont la preuve est présente ; aucun n'est forcé. Sans preuve, la cause est `undetermined` (jamais inventée). La confiance est la force de la règle (0–1), pas une probabilité calibrée.

| Facteur | Preuve exigée |
|---|---|
| `awareness` | le tueur n'a jamais été vu avant la mort ; 0,7 s'il était audible (tir < 3500 u, course < 1100 u dans la seconde) ou vu par un coéquipier dans les 2 s (hypothèse : information partagée), 0,4 sinon (angle non couvert) |
| `placement` | viseur à au moins 15° du tueur quand il est apparu |
| `aim` | tueur en vue au moins 300 ms, tirs sans toucher (0,6) ou aucun tir (0,4) |
| `recoil` | ≥ 3 balles de rafale mesurées, compensation moyenne < 30 % |
| `movement` | au moins la moitié des tirs du duel en mouvement ou en l'air |
| `opponent_execution` | tué en moins de 350 ms après être apparu, viseur à moins de 5° |
| `decision` | au moins deux adversaires en ligne de vue au moment de la mort |
| `utility` | aveuglé (0,7), ou tué à travers une fumée (0,4) |
| `support` | aucun coéquipier à moins de 800 u et aucun ne voit le tueur dans les 2 s |
| `economy` | arme valant au plus la moitié de celle du tueur (≥ 1000) |

Les facteurs techniques (réseau, images par seconde) ne sont **pas mesurables** depuis un replay : ils sont listés comme tels. Le facteur principal (`death.primary_cause`) est celui de plus forte confiance.

## Teammate Interference Score

Incidents : balle dans un coéquipier, flash alliée, blocage (moins de 40 u pendant au moins 0,4 s), angle redondant (moins de 300 u, vues à moins de 10°, au moins 2 s, aucun adversaire en vue). Gravité 0–1 (dégâts, durée), doublée quand l'un des deux meurt dans les 2 s avec un adversaire en vue (conséquence observable, pas une preuve de cause). Score par round = Σ gravité / rounds. **Le TIS décrit des frictions de jeu ; il n'accuse personne d'intention** et n'alimente aucune sanction.
