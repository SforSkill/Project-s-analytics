# Sous-scores S-*

Module `crates/ps-analytics/src/scores.rs`, métriques `rating.s_*` (statut `experimental`).

## Définition

Pour chaque composante d'un sous-score :
- `x` est la valeur du joueur dans le match (ratio `n / d` ou médiane des échantillons non censurés), retenue seulement avec au moins 5 observations ;
- `m` est la **moyenne du lobby du même match**, calculée sur les joueurs qui ont la composante, à condition qu'il y en ait au moins 2 ;
- la comparaison est bornée comme dans le S-Rating 0.2 : `c = 2x / (x + m)` si plus haut vaut mieux, `2m / (x + m)` sinon. On a `c = 1` à la moyenne, `0 ≤ c < 2`. Si `x + m = 0`, la composante est absente (aucune référence).

Le sous-score est la **moyenne simple** de ses composantes présentes, avec au moins 2 composantes. Sur plusieurs matchs, il s'agrège en `Σ rounds·S / Σ rounds`, c'est-à-dire une moyenne pondérée par les rounds.

**Aucun coefficient n'est choisi à la main.** Les poids sont égaux et la référence est le lobby. Ce choix est documenté, pas ajusté. **Aucune composante ne dépend d'un modèle**, donc un sous-score ne dépend jamais d'un modèle expérimental.

| Sous-score | Composantes |
|---|---|
| S-Aim | première balle touchée, tête, kills par engagement, temps sur cible, précision des flicks, suivi sur cible, erreur de visée (médiane, plus bas = mieux) |
| S-Movement | contre-strafe, tirs à vitesse précise, tirs en mouvement (−), délai arrêt-tir (−) |
| S-Position | morts isolées (−), morts exposé à plusieurs (−), pré-visée, erreur de placement du viseur (−) |
| S-Impact | kills et dégâts par round, rounds à plusieurs kills, ouvertures gagnées, clutchs gagnés |
| S-Decision | morts par décision (−) ou économie (−), utilitaires perdus à la mort (−) |
| S-Space | tentatives d'ouverture, temps d'attention adverse attiré, poses |
| S-Team | morts échangées, kills d'échange, couverture, assistances, interférences (−) |
| S-Awareness | morts prises de dos (−), menaces ignorées (−), morts par manque d'information (−) |
| S-Utility | ennemis aveuglés par round, durée par flash, dégâts de grenade, conversion des flashs, flashs alliées (−) |
| S-Economy | dégâts par 1000 dépensés, valeur obtenue, rounds gagnés en infériorité d'équipement |
| S-Adapt | KAST après une défaite, morts au même endroit (−), KAST après une série de défaites |

S-Consistency et S-Growth portent sur plusieurs matchs. Ils sont calculés côté serveur du site, sur la série des matchs du profil (voir le dépôt du site), jamais dans le navigateur.

## Limites

- **Référence au lobby.** Un 1,20 dans un lobby faible ne vaut pas un 1,20 dans un lobby fort. Quand la pool humaine sera suffisante, la référence deviendra la population de la pool (normalisation par carte et par version).
- **Lobby dégénéré.** Une composante nulle pour tout le lobby n'a pas de référence. C'est le cas de S-Awareness entre bots, qui ne meurent jamais pris de dos : le score est alors absent, pas égal à 1.
- **Pas de validation de construit.** On ne sait pas encore si S-Aim prédit le résultat des duels. Il faut des matchs humains, et le test prévu est la corrélation entre S-Aim et xD/DAE avec un modèle validé.
