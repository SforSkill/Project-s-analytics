# Player intelligence (phase 3)

Modules added in phase 3 (domains J, K, L and M of the backlog). Every output
carries a version, every estimate its sample and its uncertainty, and missing
data stays missing: `None`/`null`, never zero. Bot data never validates a
model; bot players get no scenario and must be left out of the style
families.

| Module | Version | What it does |
|---|---|---|
| `roles.rs` | 1.0 | Ten roles, multi-label, with a probability per player, side, phase, round and match |
| `dna.rs` (`styles`) | 1.0 | Style families: Gaussian mixture on DNA percentiles, interpretable traits, mixed profiles |
| `cluster.rs` | 0.1 | Clustering primitives: scaler, PCA (Jacobi), k-means++, diagonal GMM + BIC, silhouette, Ward, HDBSCAN |
| `progress.rs` | 1.0 | Coach v1: recurring errors, regressions, period report, each with its confidence |
| `skilltree.rs` + `data/skill-tree.json` | 1.0 | 14 skills, levels 0–5 from thresholds, level range from the 95 % interval |
| `training.rs` | 1.0 | SM-2 spaced repetition, 2-up/1-down difficulty staircase, curriculum, transfer to matches |
| `lab.rs` | 1.0 | Personal experiments: A/B, ABBA, randomised blocks, washout, effect size, uncertainty |
| `scenario_gen.rs` | 1.0 | Native training scenarios from real deaths |
| `intelligence.rs` | 1 | `intelligence.json`, written by `ps-analyze` next to `match.json` |

## Roles (`roles.rs`)

Roles: Entry, Trader, Support, Lurker, Anchor, Rotator, Closer, Sniper,
Playmaker, Objective. Each role is read from **events** of the match
(`evidence`), each pointing to a round and a tick:

| Role | Event |
|---|---|
| Entry | either side of the round's opening duel (`opening_kill`, `opening_death`) |
| Trader | killing the enemy who just killed a teammate (`trade_kill`) |
| Support | an enemy flashed, a smoke or fire thrown |
| Lurker | on attack, at least half of the round's alive samples farther than `LURK_DISTANCE` (1100 u) from every teammate |
| Anchor | on defense, at least half of the alive samples within `SITE_MARGIN` (400 u) of one site, without changing site |
| Rotator | on defense, reaching a second site after a first one |
| Closer | a clutch (last alive of the team) |
| Sniper | a kill with a scoped rifle |
| Playmaker | a multi-kill round |
| Objective | a plant or a defuse |

Events are counted per scope: match, side, phase (early < 25 s, mid, late >
60 s) and round.

The probability of a role is not a score: with `k` of the team's `n` events of
that kind, the posterior of the player's share under a Jeffreys prior
Beta(½, ½) gives P(share > 1.25 / team size), the chance that the player does
it at least 25 % more than an even split (`LIFT`). Under `MIN_TEAM_EVENTS` (5)
team events, or when the team is smaller than five, the probability is `None`.
Roles are multi-label: a player can be Entry and Trader with high
probabilities, and no role is assigned by elimination. `compare_in_role`
compares players in the same role only, and `merge_matches` sums counts over
matches (never averages probabilities).

## Style families (`dna::styles`)

Input: the players' DNA (percentiles on the ten axes, `docs/statistics.md`).
Only axes ranked for at least 80 % of the players are used, players with a
missing axis are skipped (counted in `skipped`), and no model is fitted under
`MIN_POPULATION` (30) players. Percentiles are standardised, then a diagonal
Gaussian mixture is fitted for k = 1…`max_k` (at most 8 and n / 10) and the
lowest BIC wins: one family is an acceptable answer.

- **Interpretable:** each family lists its traits, the axes whose mean departs
  from the population by at least `TRAIT_GAP` (0.5 standard deviation),
  largest first.
- **Mixed profiles:** every player keeps the probability of each family; the
  profile lists the families above `MIXED_SHARE` (0.25). A player between two
  styles shows both.
- **Separation:** the mean silhouette of the hard assignment is reported.

The other algorithms of `cluster.rs` (PCA, Ward, HDBSCAN with noise) are
there for the exploration tools and are tested on synthetic data with a known
answer. Without human matches there is no population: the families stay empty,
and bot matches are never used in their place.

## Coach v1 (`progress.rs`)

No language model and no fabricated diagnosis: every point comes from counts,
with its confidence.

- **Recurring errors:** a death cause is recurring when it is at least 25 %
  of the deaths in at least half of the matches, over at least 3 matches and
  20 deaths. The examples point to rounds and ticks of the replays.
- **Changes and regressions:** the last 5 matches against the 5–20 before
  them, Welch test (α = 0.05) and Hedges' g. A regression is a significant
  change in the wrong direction.
- **Period report:** each metric over a period, with its interval.

`Confidence` is shown with every sentence. For a recurring error: `high`
when the lower bound of the 95 % interval of the share clears 25 % with at
least 60 deaths, `medium` when the lower bound clears it, `low` when only the
estimate does. For a change: `high` for p < 0.01, `medium` for p < 0.05, `low`
otherwise. Under the minimums nothing is said at all.

## Skill tree (`skilltree.rs`)

`data/skill-tree.json` holds 14 skills in three categories (mechanical:
first_shot, headshot_aim, reaction, spray_control, counter_strafe,
accurate_movement; tactical: crosshair_placement, duel_selection,
opening_duels, economy; team play: utility_flash, trading, consistency,
discipline). Each skill names its registry metrics, with five thresholds and a
minimum sample per metric, its prerequisites, its Academy exercises and its
replay tags. A test checks that every metric exists in the registry with the
same direction.

The level of a skill is the **lowest** level among its measured metrics (count
of thresholds passed). The level range comes from the metric's 95 % interval.
A metric under its minimum sample is **not measured**: when no metric is
measured the skill's level is `None`, never 0. Confidence: `none` without
data, `low` when a metric is missing or the range spans 2 levels or more,
`medium` for one level, `high` otherwise. A skill is locked while a
prerequisite has no level or level 0. There are no experience points: levels
come only from the measures. The website evaluates the same tree from the
hub's aggregates (`App\Players\SkillTree`, with a copy of the JSON).

## Training (`training.rs`)

- **Spaced repetition:** SM-2 per exercise (`Card`): quality 0–5 from the
  share of successes, interval 1, 6, then × ease; ease ≥ 1.3; a quality under
  3 starts over.
- **Difficulty:** 2-up / 1-down staircase, step 0.05, which converges to
  about 71 % success.
- **Curriculum:** the weakest unlocked skills first, with their exercises.
- **Transfer, measured apart:** the change of a trained metric in **matches**
  (never training results) between before and after the training period,
  minus the mean change of untrained control metrics, in baseline standard
  deviations (difference in differences). Under `TRANSFER_MIN_MATCHES` (5)
  matches on each side, or without a significant test, the transfer is
  « not measured yet », never « no effect ».

The website keeps the same rules in `resources/js/lib/academy/training.ts`
(tests mirror each other).

## Lab (`lab.rs`)

A plan fixes the design before any data: `AbRandom` (seeded, balanced random
order), `Abba` (blocks A B B A) or `RandomisedBlocks`. Sessions just after a
switch are washout: played, excluded from the analysis. The analysis gives B −
A with its 95 % interval (Welch, or the ABBA estimator that removes linear
drift), the p-value, Hedges' g, a bootstrap interval, and for proportions
P(rate B > rate A) under Beta(1, 1) priors. The verdict is `not_enough_data`,
`inconclusive` (interval contains 0), `b_better` or `a_better`. Outcomes come
from the Academy or training only: a competitive match is never a lab session.

## Scenario generator (`scenario_gen.rs`)

For each death of a non-bot player whose death analysis is confident enough
(`MIN_CONFIDENCE` 0.5), the generator rebuilds the state 3 s before
(`LEAD_S`): the victim's position, view, health, armour and weapons; the
killer and the players who damaged the victim become bot opponents at their
positions. Success: kill every opponent and survive, within 15 s. The metrics
an attempt is measured on depend on the cause of death (`metrics_for`). Every
scenario is validated by the native simulation (`Scenario::validate`); a death
that cannot give one is listed in `skipped` with its reason.

The test `tests/intelligence.rs` generates the scenarios of the golden replay
`de_foundry-s7`, plays one with `ps_sim_net::scenario::run`, and re-plays its
replay with no state mismatch. The scenarios are written in
`intelligence.json`. They are played in the browser (Academy, `?match=<id>`)
or in the game (`Project-S --play-scenario <file>`, console command
`scenario`). The replay of a scenario carries an `Origin`: ingestion refuses
it, so training never enters competition statistics.

## Ingestion: native state, signature, practice replays

- `analyze` reads the replay with `ps_sim_net::record::read_replay` (PSRP v1
  and v2) and compares the simulation with the **native state** hashes the
  server recorded every 128 ticks. The `native_state` check of the validation
  report fails at the first tick where they differ. A v2 file without a
  verified trailer, or a v1 file whose frames stop before its end, is reported
  as truncated.
- `[ingest] replay_keys` maps a server id to its Ed25519 public key (hex).
  `MatchSource.signature` is `verified`, `invalid`, `absent` or `no_key`. A
  match is official only when its replay verifies, or when no key is
  configured for its server. The private key stays on the server and never
  enters a repository.
- Replays with an `Origin` (retry, scenario, branch, checkpoint) are refused:
  training never enters competition statistics.
- `ps-analyze` writes `intelligence.json` and a copy of the native replay
  (`replay.psrp`, for the exact replay of the website) next to `match.json`.
