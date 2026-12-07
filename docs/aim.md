# Aim : reconstruction, flicks, suivi, recul

Module `crates/ps-analytics/src/aim.rs` (analyse v4). Résolution : le tick (7,8 ms à 128 Hz) ; rien n'est interpolé en dessous.

## Données lues

| Donnée | Source | Précision |
|---|---|---|
| Vue (pitch, yaw) par tick | re-simulation déterministe du replay (`Exposure.frames`) | exacte (état du serveur) |
| Direction du centre de la tête adverse | hitboxes posées de la simulation (`ps_hitreg::hitboxes`) | exacte |
| Hitbox sous le viseur | lancer de rayon contre les hitboxes posées | exacte |
| Décomposition d'un tir | `ShotAim` : vue + recul + dispersion, tels que la simulation construit la balle | exacte |
| Ligne de vue | visibilité de la simulation (géométrie de la carte ; fumées non prises en compte) | contextuelle |

## Définitions

- **Erreur angulaire** : `atan2(|u×v|, u·v)` (exacte près de 0°, contrairement à `acos`).
- **Engagement** : période où l'adversaire est en ligne de vue du joueur vivant. Les temps mesurés depuis son début (kill, acquisition, changement de cible, réaction à l'échange) sont **censurés** quand l'événement n'arrive pas avant la fin de l'observation ; leur médiane est celle de **Kaplan–Meier** (une médiane des seules valeurs observées favoriserait les événements rapides). Encodage des échantillons : une valeur `v < 0` est censurée à `−v − 0,5` ms.
- **Flick** : la vitesse angulaire de la vue dépasse 300 °/s et le mouvement dure tant qu'elle reste au-dessus de 60 °/s ; il doit commencer à au moins 2° de la cible et diviser l'erreur au moins par deux. Dépassement / arrêt court : projection de l'erreur finale sur l'erreur initiale (`r > 1` : dépassement de `(r − 1)·amplitude`).
- **Suivi** : segments visibles où la cible traverse la vue à au moins 15 °/s, viseur déjà proche (≤ 3 rayons de tête, au moins 1°), d'au moins 32 ticks. Retard = décalage (0 à 32 ticks) qui minimise l'écart quadratique entre la vue décalée et la trajectoire de la cible.
- **Micro-ajustements** : changements de direction d'un mouvement lent (5–120 °/s) avec le viseur sur la cible.
- **Recul** : pour les balles 2 et suivantes d'une rafale, *erreur sans compensation* = vue de la première balle + recul ; *erreur résiduelle* = vue + recul ; compensation = `1 − résiduelle / sans compensation` bornée à [−1, 1] (mesurée seulement si le recul atteint 0,5°). Contrôle vertical / horizontal : `|Δvue + recul|` par axe. Surcompensation : correction verticale > 125 % du recul.
- **Erreur de visée / recul / dispersion** : séparées par construction (`ShotError`), jamais confondues. L'erreur de mouvement est la dispersion due à la vitesse (incluse dans la dispersion de la simulation) ; la part du mouvement est aussi mesurée par `movement.*`.

Les seuils sont des **définitions de mesure**, pas des coefficients de niveau : ils sont listés dans les `parameters` de chaque métrique du registre et ne sont pas calibrés sur des matchs humains (statut `experimental`).

## Tests

`aim::tests` (cas construits à la main : dépassement exact de 2°, arrêt court de 3°, retard de 6 ticks retrouvé, passage du yaw ±180°, médiane de Kaplan–Meier) et `tests/advanced.rs` (sur les matchs golden : erreur totale ≤ visée + recul + dispersion, censure cohérente avec les kills observés).
