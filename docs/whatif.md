# Retries contrefactuels (`whatif`, version 0.1)

« Et si ce joueur avait tenu sa position au lieu d'avancer ? » Pour chaque mort d'un joueur humain, l'analyse rejoue le moment avec une seule différence et compare avec ce qui s'est vraiment passé. Code : `crates/ps-analytics/src/whatif.rs`, sur le branchement de replay de la simulation (`ps_sim_net::branch`, `Project-s-simulation/docs/replay-branching.md`). Aucun second moteur : la branche est la même simulation, clonée au tick de départ.

## Règle

- Fenêtre : de 1,5 s avant la mort (`BEFORE_TICKS` = 192) à 3 s après (`AFTER_TICKS` = 384), bornée par la fin du replay.
- Changement « tenir la position » (`hold`) : la victime relâche les touches de déplacement (avant, arrière, gauche, droite, saut) pendant toute la fenêtre. Sa visée, son accroupissement et ses tirs restent ceux de l'enregistrement.
- Les autres humains gardent leurs commandes enregistrées : ils ne réagissent pas au changement. Les bots redécident, puisqu'ils font partie de la simulation.
- Au plus `MAX_RETRIES` (64) retries par match, dans l'ordre des morts ; les suivantes sont comptées dans `skipped_limit`.

## Limite : les bots ne sont pas rejouables

Les commandes d'un bot sont recalculées par la simulation à chaque tick : modifier ses commandes enregistrées n'a aucun effet. Les morts de bots sont comptées dans `skipped_bots`, et un match de bots seuls n'a aucun retry. Pour des données de développement rejouables, `ps-analyze record-bots --as-humans FICHIER` écrit le même match comme si chaque bot était un humain (les commandes produites par les bots, enregistrées à chaque tick). Ce second fichier est un match à part entière : son déroulement peut différer de l'enregistrement « bots ».

## Sortie : `whatif.json`

| Champ | Sens |
|---|---|
| `version`, `path_every` | version du module, pas d'échantillonnage des trajectoires (8 ticks = 16 Hz) |
| `retries[].kill` | index de la mort dans `match.json` `kills` |
| `victim`, `killer`, `round`, `death_tick` | références `pid` comme dans `match.json` |
| `from`, `until` | fenêtre simulée |
| `change` | `hold` |
| `diverged_at` | premier tick où l'état diffère de l'enregistrement (`state_hash`) ; `null` : le changement n'a rien changé (la victime ne bougeait pas) |
| `survived` | la victime est vivante à `until` dans la branche |
| `recorded_kills`, `alternative_kills` | morts de la fenêtre (`tick`, `killer`, `victim`), même datation que `match.json` |
| `paths` | victime puis tueur : positions (pieds, unités du jeu) tous les `path_every` ticks depuis `from`, enregistrées et dans la branche ; `null` quand le joueur est mort |
| `refused_inputs` | entrées enregistrées refusées dans la branche (achat d'un joueur désormais mort) |
| `skipped_bots`, `skipped_limit` | morts non retentées |

Ce n'est pas une prédiction : c'est la simulation déterministe du jeu rejouée avec un seul changement, les autres humains gardant leurs gestes. Le site le présente ainsi.

## Tests

`crates/ps-analytics/tests/whatif.rs` (voir [testing.md](testing.md)).
