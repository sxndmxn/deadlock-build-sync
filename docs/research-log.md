# Research log

This log records experiments on the build method.
Each entry states a hypothesis, the method, the result, and the decision.
The research program repeats experiments on extracted runs.
Run `blood run --release deadlock.research.main -- --help` to list its commands.
The `cargo` commands in the entries are records of the earlier Rust version.

Unless an entry states otherwise, the data is run `20261012T233433Z`.
This run uses the patch of 2026-10-09, Ritualist I to Eternus V, 41 heroes, and 270,708 player matches.
The test fold contains the last 20% of matches by start time.

## Summary

| Entry | Question | Result | Decision |
| --- | --- | --- | --- |
| E0 | Does a smaller effect scale give better builds? | A large gain did not repeat, and rare items entered CORE | Superseded by E14 |
| E1 | Are rare item effects reliable? | No. Rare items had the least reliable effects | Test stronger penalties |
| E2 | Which ridge penalties predict best? | 200 and 300, on four runs and E15 | Changed from 5 and 100 |
| E3 | Is net worth growth a better outcome? | Reliable, but it measures soul income | Rejected |
| E4 | Do item effects depend on the team lead? | No | No "IF BEHIND" panel |
| E5 | Does a test of all items find counter items? | No. The enemy composition explained the gain | Use directed tests |
| E6 | Does armor win more against the matching damage type? | Yes, with a holdout confirmation | VS WEAPON and VS SPIRIT |
| E7 | Does the panel rule hold on short runs? | No. It dropped real panels | Remove a panel only for z below −2 |
| E8 | Do item effects depend on rank? | No | One build for the rank range |
| E9 | Does anti-heal win more against enemy sustain? | Yes, with a negative control | VS SUSTAIN |
| E10 | Does debuff removal win more against crowd control? | No, the opposite | No panel. Share conditions remove wealth |
| E11 | Do additional builds add win signal? | Corrected by E30: a small positive signal | Keep them |
| E12 | Do players adapt armor to the enemy team? | Yes, partly | Keep the panels |
| E13 | Do players sell early items? | Most early items are upgraded, not sold | No sell instructions |
| E14 | Is the effect scale 0.05 better than 0.1? | Yes, in a paired test, and in E15 | Changed to 0.05 |
| E15 | Do the changes hold on new matches? | Yes, except VS SPIRIT on one run | Keep all |
| E16 | Does a 3% adoption floor help? | Corrected by E30: yes, on seven runs | 3% floor |
| E17 | Are per-hero confidence labels reliable? | No. A pooled estimate predicts better | Pooled labels |
| E18 | Does the effect term help in the lane phase? | Yes, at each landmark | One scale for all phases |
| E19 | Do more days of matches give better builds? | Corrected by E30: yes | Sync again later in a patch |
| E20 | Does armor penetration win more against armor? | No | No panel |
| E21 | Do situational items add win signal? | Yes, on five runs | Keep the TIER rule |
| E22 | Are builds stable between match samples? | The effect term halves the stability | Keep 0.05. Note the trade-off |
| E23 | Does an uncertainty weight stabilize builds? | Only slightly | Not added |
| E24 | How much does a build change between syncs of one patch? | About 30% of CORE | Owner decision |
| E25 | Do the later decisions hold on more new matches? | Yes, all four predictions | Keep all |
| E26 | Does the majority imbue target win at least as often? | Yes, slightly more on four runs | Keep the rule |
| E27 | Can the model drop hero-specific item effects? | No. They improve predictions on six runs | Keep the hero level |
| E28 | Do the results hold on a fifth patch? | Yes, all six predictions | Keep all |
| E29 | Are the counter test errors correct? | Yes. Placebo z values are standard normal | No change |
| E30 | Are the pooled agreement tests correct? | No. Hero differences biased them. Corrected | Floor added. E11 and E19 reversed |
| E31 | Do counter effects hold within each hero? | Yes | Production uses hero terms |
| E32 | Is the scale 0.025 better with the floor? | Yes, on seven runs, with less stability | Changed to 0.025 |
| E33 | Is the final rule better than the original rule? | Yes, on seven runs | No change |
| E34 | Are the per-hero test errors correct? | Yes, after E30 | No change |
| E35 | Do rejected counter groups work within each hero? | No | No change |
| E36 | Does the key item add signal beyond CORE? | No | Keep it as a name only |
| E37 | Which gate rejects the additional builds of Ivy, McGinnis, and Viscous? | The two-item count rule. The 30% cost share never decided | Options added, default unchanged |
| E38 | Do melee items win less against Vindicta, Grey Talon, Lash, and Celeste? | No, also not for Viscous alone | No matchup note |
| E39 | Does the test of an additional build against the main build replicate? | Yes on 18 days, no on 6 days | Test again on new matches (E41) |
| E40 | Do additional builds with one distinct item add signal? | Yes, on two runs | Default changed to 1 |
| E41 | Does the contrast replicate on new matches? | Yes | Remove builds that test worse. Mark the BEST build |

## E0: effect scale of the item score

**Hypothesis.** The item score `ln(adoption / 0.03) + effect / scale` gives better builds than adoption alone.

**Method.** `compare_item_scoring` estimates item effects once from development matches.
It assembles every hero's build for each scale and tests all builds with one pooled agreement model on the test fold.

**Result.** The scales from `inf` (adoption only) to 0.05 gave agreement coefficients from 0.078 to 0.115, with standard errors near 0.020.
The scale 0.025 gave 0.281 ± 0.021. See the table in [Build method](build-method.md#comparison-with-simpler-choices).

**Analysis.** At the scale 0.025, 32.9% of CORE items had an adoption below 3%. At the scale 0.1, the share was 1.1%.
The median CORE item adoption fell from 40.5% to 9.5%.
Healing Rite entered CORE for all 41 heroes with a mean adoption of 1.1%.
Of the buyers of Healing Rite, 36% sell it and 51% use it as a component of an upgrade.
Entry E13 corrects an earlier value of 83% sold, which counted upgrades as sales.
Thus, ownership of Healing Rite at a late landmark identifies the rare players who neither sold nor upgraded it.

The team lead before each purchase was at most 0.017 for every item with at least 300 buyers.
Thus, these items do not win because players buy them when their team is already ahead.

**Decision.** Do not change the scale. The agreement test rewards the same association that the effect estimate measures.

## E1: reliability of item effects

**Hypothesis.** Effect estimates for rare items are mostly noise.

**Method.** `export_split_item_effects` estimates item effects separately on development matches with even and odd identifiers.
The correlation between the two samples measures reliability. Each sample has half of the development data.

**Result.**

| Adoption | Hero model correlation | Global model correlation | Global effect standard deviation |
| --- | --- | --- | --- |
| Below 1% | 0.33 | 0.21 | 0.143 |
| 1% to 3% | 0.48 | 0.56 | 0.111 |
| 3% to 10% | 0.46 | 0.63 | 0.087 |
| 10% or more | 0.46 to 0.52 | 0.70 | 0.077 |

**Analysis.** Rare items have the least reliable effects and the largest spread of effects.
The global ridge penalty of 5 does not shrink rare items enough. Hero models inherit this noise from the global prior.

**Decision.** Test stronger ridge penalties (E2).

## E2: ridge penalties

**Hypothesis.** The ridge penalties of 5 (global) and 100 (hero) are too weak.

**Method.** `compare_effect_models` fits the effect models on development matches for each penalty pair.
It predicts the match result of each test state at the three phase landmarks and measures the mean log loss.
The difference to the first pair uses the same states. Its standard error treats each match as one independent unit.
Penalties of 10⁹ remove all item effects and give the baseline.

**Result.** The test has 144,195 states.

| Global penalty | Hero penalty | Log loss | Difference to current | Standard error |
| --- | --- | --- | --- | --- |
| 5 | 100 | 0.514579 | 0 | 0 |
| 10⁹ | 10⁹ | 0.514723 | +0.000144 | 0.000189 |
| 200 | 200 | 0.514379 | −0.000200 | 0.000050 |
| 200 | 300 | 0.514363 | −0.000216 | 0.000065 |
| 1000 | 300 | 0.514360 | −0.000219 | 0.000084 |
| 1000 | 1000 | 0.514425 | −0.000154 | 0.000117 |
| 5000 | 3000 | 0.514543 | −0.000036 | 0.000154 |

**Analysis.** With the current penalties, item effects do not predict match results significantly better than no item effects.
Penalties near 200 (global) and 200 to 300 (hero) are better than the current penalties by 3 to 4 standard errors.
After net worth, team lead, and rank, item ownership adds little information about the match result.

**Replication.** The same test ran on two earlier patches.

| Run | Patch | Test states | No item effects | Penalties 200 and 300 |
| --- | --- | --- | --- | --- |
| `20261012T233433Z` | 2026-10-09 | 144,195 | +0.000144 ± 0.000189 | −0.000216 ± 0.000065 |
| `20261003T172322Z` | 2026-09-30 | 77,683 | −0.000385 ± 0.000270 | −0.000497 ± 0.000116 |
| `20260913T235155Z` | 2026-08-22 | 546,581 | +0.000468 ± 0.000099 | −0.000180 ± 0.000025 |

Each value is the log loss difference to the penalties 5 and 100.
The penalties 200 and 300 were better on each patch, by 3.3 to 7.2 standard errors.
They were best or within one standard error of the best pair in each run.
On the largest run, the item effects predict significantly better than no item effects. Thus, the effects are a weak but real signal.

**Holdout.** The run `holdout-20260916` did not exist when the penalties were selected. It has 583,496 test states.
Compared with the penalties 5 and 100, no item effects gave +0.000515 ± 0.000086, and the penalties 200 and 300 gave −0.000133 ± 0.000023.
The penalties 1000 and 300 gave the same value. The selected penalties were best again.

**Decision.** Use the penalties 200 (global) and 300 (hero).

**Effect on the builds.** The run `20261012T233433Z` made builds with both penalty pairs.
For the main builds of 40 heroes, the mean Jaccard overlap of the CORE item sets was 0.78.
The key item changed for 12 heroes, and the confidence label changed for 7 heroes.
The catalog had 66 builds instead of 63. The labels were 10 `strong`, 32 `moderate`, and 24 `limited`, instead of 9, 36, and 18.
No item entered or left CORE for more than 5 heroes.

## E0 repeated with the new penalties

**Result.**

| Effect scale | 2026-10-09 coefficient | Rare CORE share | 2026-09-30 coefficient | Rare CORE share |
| --- | --- | --- | --- | --- |
| `inf` | 0.078 ± 0.021 | 0% | 0.011 ± 0.028 | 0% |
| 0.4 | 0.133 ± 0.021 | 0% | 0.013 ± 0.027 | 0% |
| 0.2 | 0.120 ± 0.020 | 0% | 0.030 ± 0.027 | 0% |
| 0.1 (installed) | 0.086 ± 0.020 | 0% | 0.032 ± 0.027 | 0.4% |
| 0.05 | 0.144 ± 0.020 | 1.4% | 0.041 ± 0.028 | 0.6% |
| 0.025 | 0.222 ± 0.021 | 14.7% | 0.054 ± 0.028 | 7.2% |

A rare CORE item has an adoption below 3% at the phase that added it.

**Analysis.** The large coefficient at the scale 0.025 did not replicate on the earlier patch. On that patch, all scales are within one standard error.
The new penalties reduced the rare CORE share at the scale 0.025 from 32.9% to 14.7%.

**Decision.** Keep the scale 0.1. The agreement test cannot separate the scales. A test with more statistical power is necessary.

## E3: net worth growth as the outcome

**Hypothesis.** The match result depends on ten other players, so it is a noisy outcome for one item choice.
The net worth growth after a landmark depends more directly on the player and can give more reliable item effects.

**Method.** A linear ridge model predicted the logarithm of net worth growth from each phase landmark to the next landmark (9 to 12, 20 to 25, and 30 to 35 minutes).
The covariates and owned items came from the phase landmark. The penalties were four times the win model penalties, because a linear row has about four times the weight of a logistic row.
The split-half method of E1 measured reliability. The code is not in the repository, because the hypothesis failed.

**Result.** Growth effects were more reliable than win effects. The correlations were 0.87 to 0.97 for growth and 0.45 to 0.75 for win.
The hero-specific part (hero effect minus global effect) was less reliable.

| Adoption | Win, hero minus global | Growth, hero minus global |
| --- | --- | --- |
| Below 3% | 0.06 | 0.18 |
| 3% to 10% | 0.12 | 0.30 |
| 10% or more | 0.21 | 0.56 |

Growth effects did not agree with win effects. For global effects of items with an adoption of 3% or more, the correlation was −0.003 at 9 minutes, 0.335 at 20 minutes, and 0.204 at 30 minutes.
The largest growth effects belonged to economy items: Cultist Sacrifice, Monster Rounds, and Trophy Collector.
Cultist Sacrifice had a negative win effect at each phase, from −0.028 to −0.064.

The global win models gave these covariate coefficients. Two samples gave similar values.

| Phase | Relative net worth | Team lead | Rank |
| --- | --- | --- | --- |
| 9 minutes | −0.02 to −0.04 | 13.4 to 13.7 | about 0 |
| 20 minutes | −0.10 to −0.21 | 25.9 | about 0 |
| 30 minutes | −0.06 to +0.02 | 34.8 to 35.6 | about 0 |

**Analysis.** Growth measures soul income, not the match result.
After the team lead, the net worth of one player adds almost no information. An item affects the match result through the team lead.
One player has about one sixth of the team net worth. A growth of 3% adds about 0.0025 to the team lead, which is about 0.065 log-odds at 20 minutes.
Thus, the win model underrates economy items by a small amount. The data cannot separate this amount from the selection of players who buy these items.

Hero-specific win effects are mostly noise. This result agrees with the large hero penalty that E2 selected.

**Decision.** Do not use growth as the outcome. Do not change the win model for economy items.

## E4: item effects that depend on the team lead

**Hypothesis.** Some items win more when the team is behind, and other items win more when the team is ahead.
This hypothesis would support an "IF BEHIND" panel.

**Method.** `compare_effect_models` with the design `200:300:lead=SCALE` adds one coefficient for each item on the team lead.
The design also adds a main term for the condition. The team lead already has a covariate, so this main term repeats it.
The standard deviation of the team lead is 0.056 to 0.072 at the phase landmarks. The scale multiplies the interaction value. A larger scale makes the penalty weaker.

**Result.** Each value is the log loss difference to the design `200:300` without interactions. The main term was not in this version of the test.

| Run | Scale 4 | Scale 16 | Scale 64 |
| --- | --- | --- | --- |
| `20261012T233433Z` | −0.000023 ± 0.000014 | +0.000061 ± 0.000058 | +0.001127 ± 0.000159 |
| `20261003T172322Z` | +0.000011 ± 0.000019 | +0.000290 ± 0.000093 | +0.002053 ± 0.000261 |
| `20260913T235155Z` | −0.000020 ± 0.000011 | +0.000058 ± 0.000030 | +0.000641 ± 0.000061 |

**Analysis.** With strong shrinkage, the interactions did not change the predictions significantly, and the sign was not stable. With weaker shrinkage, the predictions became worse.

**Decision.** Do not make an "IF BEHIND" panel. The data gives no evidence that item effects depend on the team lead.

## E5: item effects that depend on the enemy damage type

**Hypothesis.** Some items win more against enemy teams that deal more spirit damage.

**Method.** The landmark query now gives `enemy_spirit_share`: the mean spirit share of the five or six enemy heroes.
The spirit share of a hero is the share of its first item purchases, by cost, in the spirit slot. It uses all ranks and folds of the run.
Hero spirit shares were from 0.04 to 0.72. The enemy team mean was 0.436 with a standard deviation of 0.062.
`compare_effect_models` with the design `200:300:spirit=SCALE` adds a main term for the enemy spirit share and one interaction for each item.
The scale 0 keeps only the main term.

**Result.** Each value is the log loss difference to the design with only the main term.

| Run | No enemy term | Scale 2 | Scale 4 | Scale 8 |
| --- | --- | --- | --- | --- |
| `20261012T233433Z` | +0.000372 ± 0.000337 | −0.000009 ± 0.000009 | −0.000006 ± 0.000021 | +0.000042 ± 0.000043 |
| `20261003T172322Z` | +0.000477 ± 0.000097 | +0.000017 ± 0.000016 | +0.000072 ± 0.000042 | +0.000261 ± 0.000089 |
| `20260913T235155Z` | −0.000005 ± 0.000021 | −0.000002 ± 0.000007 | +0.000010 ± 0.000014 | +0.000055 ± 0.000024 |

**Analysis.** An earlier version of this test had no main term. It showed an improvement of 3.7 standard errors on one run.
The main term explains that improvement: the enemy composition predicts the match result on two runs.
The 156 item interactions add no information to the main term.

**Decision.** A test of all items at once cannot find counter items. Test a small group of items with a stated direction (E6).

## E6: defensive items against the matching damage type

**Hypothesis.** Spirit defense items win more against enemy teams with a high spirit share.
Weapon defense items win more against enemy teams with a low spirit share.

**Method.** `estimate_counter_interactions` fits one global model for each phase with all matches of the run.
The model adds a main term for the enemy spirit share and two interaction terms.
Each term is the number of owned items in one group multiplied by the standardized enemy spirit share.
The standard errors come from the model Hessian. They treat each state as independent, so they are too small.

The first groups were these items:

1. Spirit defense: Spirit Shielding, Enchanter's Emblem, Spirit Resilience, Counterspell, Witchmail, and Dispel Magic.
2. Weapon defense: Weapon Shielding, Battle Vest, Bullet Resilience, Metal Skin, Plated Armor, and Return Fire.

**Result for the groups.**

| Run | Phase | Spirit defense | Weapon defense |
| --- | --- | --- | --- |
| `20261012T233433Z` | 9, 20, 30 minutes | +0.002, +0.007, +0.020 | −0.051, −0.014, −0.034 |
| `20261003T172322Z` | 9, 20, 30 minutes | +0.022, +0.001, +0.015 | −0.038, −0.024, −0.025 |
| `20260913T235155Z` | 9, 20, 30 minutes | +0.006, +0.007, +0.008 | −0.031, −0.021, −0.038 |

All 18 signs agree with the hypothesis. On the largest run, the weapon defense values are 2.5 to 4.2 standard errors from zero.

**Result for each item.** The values pool three runs and three phases by inverse variance. The z values are too large, because the phases of one run share matches.

| Group | Item | Expected signs | Pooled value | z |
| --- | --- | --- | --- | --- |
| Weapon defense | Battle Vest | 9 of 9 | −0.020 | −3.8 |
| Weapon defense | Metal Skin | 6 of 9 | −0.058 | −3.6 |
| Weapon defense | Bullet Resilience | 7 of 9 | −0.057 | −3.0 |
| Weapon defense | Plated Armor | 5 of 9 | −0.057 | −2.7 |
| Weapon defense | Return Fire | 5 of 9 | −0.041 | −2.4 |
| Weapon defense | Weapon Shielding | 7 of 9 | −0.030 | −2.3 |
| Spirit defense | Spirit Resilience | 7 of 9 | +0.029 | +4.7 |
| Spirit defense | Spirit Shielding | 5 of 9 | +0.017 | +3.0 |
| Spirit defense | Enchanter's Emblem | 7 of 9 | +0.006 | +1.4 |
| Spirit defense | Witchmail | 4 of 9 | +0.006 | +0.4 |
| Spirit defense | Dispel Magic | 4 of 9 | −0.003 | −0.6 |
| Spirit defense | Counterspell | 4 of 9 | −0.013 | −1.8 |

**Analysis.** All six weapon defense items agree with the hypothesis.
Of the spirit defense items, only the two items that give spirit resist without another main function agree.
Counterspell blocks abilities, and Dispel Magic removes debuffs. They do not reduce spirit damage.
At the 10th and 90th percentiles of enemy teams, the difference is about 0.05 log-odds for each item.

The item assets cannot select these groups automatically.
The `IntrinsicallyProvidedInAbility` flag marks both own armor, such as Spirit Resilience, and enemy debuffs, such as Mystic Vulnerability.
Plated Armor has no resist property.

**Decision.** The spirit group was selected after the results were known. A run that did not take part in the selection must confirm it.

**Clustered errors.** The two teams of a match have opposite results, and the players of a team share one result.
`RidgeFit::clustered_standard_error` treats each match as one independent cluster.
For the final groups, the clustered errors were close to the earlier errors for weapon defense. They were up to two times larger for spirit defense at 9 minutes, because few players own these items in the lane phase.

The final groups were the six weapon defense items and two spirit defense items: Spirit Shielding and Spirit Resilience.

| Run | Phase | Spirit defense | Weapon defense |
| --- | --- | --- | --- |
| `20261012T233433Z` | 9, 20, 30 minutes | −0.014, +0.011, +0.021 | −0.051, −0.015, −0.036 |
| `20261003T172322Z` | 9, 20, 30 minutes | −0.016, +0.002, +0.022 | −0.039, −0.024, −0.027 |
| `20260913T235155Z` | 9, 20, 30 minutes | +0.035, +0.025, +0.033 | −0.031, −0.023, −0.042 |

**Holdout.** Before the test, these predictions were stated: weapon defense is negative at each phase, and spirit defense is positive at 20 and 30 minutes.
The holdout run `holdout-20260916` used the patch of 2026-09-16 to 2026-09-30 with 1,064,604 player matches. No selection run used these matches.

| Phase | Spirit defense | z | Weapon defense | z |
| --- | --- | --- | --- | --- |
| 9 minutes | +0.040 ± 0.019 | +2.2 | +0.012 ± 0.011 | +1.1 |
| 20 minutes | +0.031 ± 0.007 | +4.2 | −0.036 ± 0.008 | −4.8 |
| 30 minutes | +0.035 ± 0.008 | +4.7 | −0.052 ± 0.009 | −5.9 |

Four of five predictions passed by more than 4 standard errors. The weapon prediction at 9 minutes failed, without statistical significance.

**Decision.** Add counter panels for 20 and 30 minutes. Do not claim a counter effect in the lane phase.
Each run repeats the test with all of its matches. The first rule showed a panel only when its group had a positive coefficient, in the direction of its damage type, at both phases. E7 replaced this rule.
This rule removes a panel when a patch changes the items. A short run can give weak evidence, so the panel description states the z value of the run.

## E7: counter panel rule on short runs

**Hypothesis.** The first panel rule requires a positive counter coefficient at 20 and 30 minutes.
The counter effect is real, so this rule should keep the panels on short runs too.

**Method.** `measure_counter_windows` divides a run into windows with equal match counts, ordered by match identifier.
Match identifiers increase with time. The holdout run gave 5 windows of 17,744 matches, near the size of a three-day run.
Run `20260913T235155Z` gave 12 windows of 6,909 matches.

**Result.**

| Run | Matches for each window | Weapon rule passed | Spirit rule passed |
| --- | --- | --- | --- |
| `holdout-20260916` | 17,744 | 5 of 5 | 5 of 5 |
| `20260913T235155Z` | 6,909 | 6 of 12 | 10 of 12 |

The smallest z value of a group in a window was from −0.69 to 2.73.

**Analysis.** At the size of a three-day run, the rule kept all panels.
At about 7,000 matches, it removed a real panel in 8 of 24 cases. The default match range starts at the current patch, so a sync soon after a patch has few matches.
The four tested patches give strong prior evidence for the effect. Thus, a short run should need clear contrary evidence to remove a panel.

**Decision.** Remove a panel only when a phase has a z value below −2. In the 34 windows, this rule kept every panel.
A real reversal, for example after an item rework, still removes the panel when the run has enough matches.
The panel description now states the z value at each phase.

## E8: item effects that depend on rank

**Hypothesis.** Item effects differ between low and high ranks in the cohort, Ritualist I to Eternus V.
This hypothesis would support a separate build for each rank range.

**Method.** `compare_effect_models` with the design `200:300:rank=SCALE` adds one coefficient for each item on the standardized rank, minus its development mean.
The standardized rank is 0 at badge 80 and changes by 1 for each 20 badges. The scale 0 keeps only the main term, which repeats the rank covariate.

**Result.** Each value is the log loss difference to the design with only the main term.

| Run | Scale 0.25 | Scale 0.5 | Scale 1 |
| --- | --- | --- | --- |
| `20261012T233433Z` | +0.000005 ± 0.000014 | +0.000035 ± 0.000031 | +0.000125 ± 0.000056 |
| `20261003T172322Z` | −0.000001 ± 0.000012 | +0.000010 ± 0.000032 | +0.000082 ± 0.000070 |
| `20260913T235155Z` | +0.000013 ± 0.000006 | +0.000043 ± 0.000012 | +0.000120 ± 0.000023 |
| `holdout-20260916` | +0.000016 ± 0.000010 | +0.000056 ± 0.000018 | +0.000151 ± 0.000029 |

**Analysis.** The rank interactions did not improve the predictions on any run. Weaker shrinkage made the predictions worse.

**Decision.** Do not make separate builds for rank ranges inside the default cohort.

## E9: anti-heal items against enemy sustain

**Hypothesis.** Anti-heal items win more when the enemy team owns more healing and lifesteal items.

**Method.** The item assets defined both groups before the test.
Anti-heal items reduce the healing of enemies: Healbane, Toxic Bullets, Decay, Crippling Headshot, Inhibitor, and Spirit Burn.
Haunting Shot has the property, but it is not in the shop of any run. Cheat Death has the property as a cost to its own buyer.
Sustain items give healing or lifesteal: Bullet Lifesteal, Spirit Lifesteal, Leech, Siphon Bullets, Healing Rite, Healing Booster, Restorative Locket, Healing Nova, Healing Tempo, Rescue Beam, Melee Lifesteal, Lifestrike, Vampiric Burst, and Extra Regen.

`estimate_enemy_item_counters` uses the items that the enemy players own at the landmark, as players can see them in the game.
The condition is the summed cost of enemy sustain items, standardized within the phase.
The spirit defense group of E6 is a negative control. It has no stated relation to enemy sustain.

**First result.** The first model had only the sustain condition.
Anti-heal had a positive coefficient at 20 and 30 minutes on all four runs.
The control was negative on six of eight cells and reached z = −2.1 on the holdout run.
Many sustain items are weapon items, so a sustain-heavy team is often a weapon-heavy team.

**Adjusted result.** The final model also adds the enemy spirit share, with its own main term and group interactions.

| Run | Anti-heal z at 20 and 30 minutes | Control z at 20 and 30 minutes |
| --- | --- | --- |
| `20261012T233433Z` | 1.7, 0.7 | −0.4, 0.7 |
| `20261003T172322Z` | 0.9, 0.7 | −0.4, −0.3 |
| `20260913T235155Z` | 3.4, 2.9 | −0.4, −1.2 |
| `holdout-20260916` | 2.0, 2.0 | −1.0, −1.1 |

The anti-heal coefficients were from +0.008 to +0.016 log-odds for each item and each standard deviation of enemy sustain.

**Analysis.** After the adjustment, the control showed no effect. Anti-heal kept the predicted sign in all eight cells and was significant on the two large runs.
The effect is about one third of the armor effect of E6.

**Decision.** Add a VS SUSTAIN panel with the anti-heal items, from the mid game. Use the same contradiction rule as E7.

**Production.** The production test fits all three groups in one model for each phase, with both conditions.
On the holdout run, this joint model gave weapon defense z = 4.4 and 5.1, spirit defense z = 4.1 and 4.1, and anti-heal z = 2.2 and 2.0 at 20 and 30 minutes, with the share condition of E10.
On run `20261012T233433Z`, 57 builds had three panels and 9 builds had two panels.

## E10: debuff removal against enemy crowd control, and the enemy wealth check

**Hypothesis.** Debuff removal items win more when the enemy team owns more crowd control items.

**Method.** The groups were fixed before the test.
Debuff removal: Debuff Reducer, Dispel Magic, Unstoppable, and Indomitable.
Crowd control: the 17 shop items, present in all four runs, with a stun, silence, tether, or slow property in the item assets.
The spirit defense group of E6 was the negative control. The test used `estimate_enemy_item_counters`.

**First result.** With the summed cost of enemy crowd control items as the condition, debuff removal was negative at 20 and 30 minutes on all four runs, with z from −0.1 to −2.4.
The control showed no effect.

**Wealth check.** A richer enemy team owns more items of each kind. Thus, a summed cost also measures enemy wealth, and E9 used the same kind of condition.
The condition changed to the share of enemy item cost in the condition items. Both tests ran again.

| Test | z at 20 and 30 minutes: `20260913T235155Z`, `20261003T172322Z`, `20261012T233433Z`, holdout |
| --- | --- |
| Anti-heal against sustain share | 3.2, 2.7; 0.7, 0.6; 1.6, 0.9; 2.1, 1.7 |
| Control against sustain share | −0.5, −1.0; −0.0, −0.4; −0.4, 0.7; −1.0, −1.4 |
| Debuff removal against crowd control share | −0.7, −1.9; −1.2, −2.3; −0.2, −1.5; −1.6, −1.4 |
| Control against crowd control share | 0.5, −0.6; −1.2, −0.1; 0.3, −0.6; 0.6, 0.9 |

**Analysis.** The anti-heal result of E9 does not depend on enemy wealth.
Debuff removal won less, not more, against crowd control. Enemy wealth does not explain this result.
A possible cause is that players buy debuff removal after crowd control has already hurt them in the match. The data cannot separate this cause from others.
This result shows that the counter method measures associations, which can contain selection. The armor and anti-heal results passed stated predictions, negative controls, and a holdout, but they remain observational.

**Decision.** Use the share condition for VS SUSTAIN. Do not add a panel for debuff removal.

## E11: the evidence of additional builds

**Hypothesis.** An additional build (variant) describes a distinct winning path.
Thus, agreement with a variant predicts the match result beyond agreement with the main build.

**Method.** `compare_variant_agreement` assembles the main build and the variants of each hero from development matches, as production does.
For each test state of a hero with variants, one pooled model uses the main agreement and the largest variant agreement.
The covariates are relative net worth, team lead, rank, and landmark. The standard errors treat each match as one cluster.

**Result.**

| Run | Heroes with variants | Main agreement | z | Variant agreement | z |
| --- | --- | --- | --- | --- | --- |
| `20261012T233433Z` | 31 | −0.094 ± 0.051 | −1.8 | +0.100 ± 0.050 | +2.0 |
| `20261003T172322Z` | 30 | +0.156 ± 0.063 | +2.5 | −0.132 ± 0.066 | −2.0 |
| `20260913T235155Z` | 30 | +0.090 ± 0.020 | +4.6 | −0.012 ± 0.021 | −0.6 |
| `holdout-20260916` | 30 | +0.197 ± 0.021 | +9.3 | −0.092 ± 0.023 | −4.1 |

**Analysis.** On the two large runs, main agreement predicts winning, and variant agreement adds nothing or has a negative coefficient.
On the holdout run, players who move from the main build toward a variant win less in similar states.
On the small runs, the sign of the variant coefficient changes between runs.
The variants select players who own a key item. Their item combinations can reflect match conditions as well as strategies.

**Decision.** The data does not support the variants as better winning paths. They can remain as play style options with their own confidence labels.
The owner decides whether to keep them. No code change.

## E12: armor choices of players against the enemy team

**Hypothesis.** Players do not adapt their armor to the enemy damage type. If true, the counter panels give new information.

**Method.** A query of the holdout run divided players in matches longer than 30 minutes into fifths by the enemy spirit share.
It measured the share of players who own at least one item of each defense group of E6 at 30 minutes.

**Result.**

| Enemy spirit fifth | Mean enemy spirit share | Own weapon defense | Own spirit defense |
| --- | --- | --- | --- |
| 1 | 0.369 | 21.9% | 19.8% |
| 2 | 0.417 | 18.7% | 23.5% |
| 3 | 0.447 | 16.8% | 25.2% |
| 4 | 0.476 | 15.4% | 27.5% |
| 5 | 0.522 | 12.9% | 31.0% |

**Analysis.** Players adapt. They own weapon defense 1.7 times as often against the most weapon-heavy fifth, and spirit defense 1.6 times as often against the most spirit-heavy fifth.
E6 shows that matched armor still wins more at this level of adaptation.

**Decision.** Keep the counter panels. They support a correct habit and name the tested items.

## E13: item sales

**Hypothesis.** Players sell many early items, so the items could show when to sell them.

**Method.** A query of the holdout run classified the first purchase of each item.
A sale at the same second as the purchase of an upgrade that uses the item as a component is an upgrade, not a sale.
For upgraded Healing Booster, 98.6% of the recorded sales had the same time as the Healing Tempo purchase.

**Result.** Only two items with at least 2,000 buyers were sold by most buyers: Golden Goose Egg (94%) and Restorative Shot (66%).
Most other early items were upgraded, for example Headshot Booster (80%) and Extra Health (60%), or kept.
Healing Rite was sold by 36% of buyers and upgraded by 51%.

**Analysis.** The landmark ownership of the build method treats an upgraded component as not owned, which is correct.
A sell instruction would apply to very few items.

**Decision.** Do not add sell instructions. Do not set the Steam `sell_priority` field, because its display in the game client is not verified.

## E14: a paired test of the effect scale

**Hypothesis.** Builds with the effect scale 0.05 add held-out signal beyond builds with the scale 0.1.

**Method.** On the two large runs, the E0 comparison with the penalties of E2 gave these agreement coefficients:

| Scale | `20260913T235155Z` | `holdout-20260916` | Rare CORE share |
| --- | --- | --- | --- |
| `inf` | 0.002 ± 0.010 | 0.040 ± 0.010 | 0% |
| 0.1 | 0.085 ± 0.010 | 0.113 ± 0.010 | 0% to 1.3% |
| 0.05 | 0.117 ± 0.010 | 0.124 ± 0.010 | 1.0% to 7.1% |
| 0.025 | 0.195 ± 0.010 | 0.200 ± 0.011 | 20.0% to 20.3% |

These coefficients use the same states, so separate standard errors cannot test a difference.
`compare_scoring_pair` assembles both builds of each hero from development matches and fits one model with both agreements on the test states.
The coefficient of the second agreement measures its signal beyond the first. The standard errors treat each match as one cluster.

**Result.**

| Run | 0.05 beyond 0.1 | 0.1 beyond `inf` |
| --- | --- | --- |
| `20261012T233433Z` | +0.212 ± 0.045 (z = 4.7) | +0.066 ± 0.035 (z = 1.9) |
| `20261003T172322Z` | +0.045 ± 0.065 (z = 0.7) | +0.047 ± 0.050 (z = 0.9) |
| `20260913T235155Z` | +0.120 ± 0.020 (z = 6.0) | +0.209 ± 0.021 (z = 10.1) |
| `holdout-20260916` | +0.088 ± 0.025 (z = 3.6) | +0.174 ± 0.019 (z = 9.0) |

**Analysis.** The 0.05 builds added signal beyond the 0.1 builds on all four runs, and significantly on three.
The 0.1 builds added clear signal beyond adoption alone on the two large runs.
The limit of E0 remains: the test measures associations that repeat in later matches, not proven causes.
The scale 0.025 again put many rare items in CORE. A further search on these four runs could fit their specific matches, so the search stopped at 0.05.

**Decision.** Use the effect scale 0.05 for CORE items. Keep the scale 0.1 for the key item value, which this test did not cover.

## E15: confirmation on new matches

**Purpose.** E2, E14, and the counter groups were tuned or selected on the same four runs. A confirmation needs matches that no earlier run used.

**Method.** The run `confirm-20261003` used the patch of 2026-09-30 from 2026-10-03 17:23, the end of run `20261003T172322Z`, to 2026-10-09 21:00, the start of the next patch.
It had 46,211 matches and 554,532 player matches. These predictions were stated before the extraction:

1. P1: the penalties 200 and 300 give a lower held-out log loss than the penalties 5 and 100.
2. P2: builds with the effect scale 0.05 add a positive coefficient beyond builds with the scale 0.1.
3. P3: the weapon defense, spirit defense, and anti-heal groups have positive production coefficients at 20 and 30 minutes.

**Result.**

| Prediction | Result | Status |
| --- | --- | --- |
| P1 | −0.000147 ± 0.000043 against the penalties 5 and 100. No item effects gave +0.000404 ± 0.000132. | Confirmed |
| P2 | +0.180 ± 0.031, z = 5.9 | Confirmed |
| P3, weapon defense | z = 2.8 and 2.1 | Confirmed |
| P3, anti-heal | z = 1.9 and 2.5 | Confirmed |
| P3, spirit defense | z = −0.2 and −0.2 | Not confirmed |

**Analysis.** The penalties, the effect scale, the weapon defense panel, and the anti-heal panel held on new matches.
The spirit defense effect was positive on four earlier runs but zero on these matches. It is less stable than the weapon defense effect.

**Decision.** Keep all three panels. The E7 rule removes a panel only for a z value below −2.
The VS SPIRIT description states the z value of each run, so a player can see weak evidence on a patch.
Repeat this confirmation after each method change, with a match window that no earlier test used.

## E16: an adoption floor for CORE items

**Hypothesis.** At the effect scale 0.05, 1% to 7% of CORE items have an adoption below 3%.
A hard adoption floor of 3% removes these items without a loss of held-out signal.

**Method.** `ItemScoring` has an optional adoption floor. The rule `0.05:0.03` blocks items with an adoption below 3%.
`compare_scoring_pair` compared the rule `0.05` (base) and `0.05:0.03` (alternative) on five runs.
The prediction was that the alternative coefficient is not significantly negative on any run.

**Result.**

| Run | Base coefficient | Alternative coefficient |
| --- | --- | --- |
| `20261012T233433Z` | −0.783 ± 0.240 | +0.930 ± 0.237 (z = 3.9) |
| `20261003T172322Z` | −1.038 ± 0.284 | +1.079 ± 0.280 (z = 3.8) |
| `20260913T235155Z` | +0.082 ± 0.070 | +0.036 ± 0.069 (z = 0.5) |
| `holdout-20260916` | −0.380 ± 0.086 | +0.513 ± 0.087 (z = 5.9) |
| `confirm-20261003` | +0.718 ± 0.139 | −0.586 ± 0.138 (z = −4.3) |

**Analysis.** The two builds differ in one or two items. Thus, the two agreements are almost the same variable, and the model divides their common effect in an unstable direction.
The large coefficients with opposite signs show this problem. The prediction failed on the confirmation run.
The paired test of E14 is valid only when the two builds differ clearly. At the scales 0.1 and 0.05, the CORE overlap was 0.70.

**Decision.** Keep the floor at 0 in production. The floor remains an option of the experiment examples.

## E17: reliability of the confidence label

**Hypothesis.** The confidence label of a build measures that hero's build. Thus, a hero gets similar results on two halves of the same test matches.

**Method.** `measure_label_halves` assembles each main build from development matches.
It tests the build separately on test matches with even and odd identifiers and correlates the coefficients across heroes.

**Result.**

| Run | Heroes | Correlation of halves | Same label | Builds with a positive mean coefficient |
| --- | --- | --- | --- | --- |
| `20261012T233433Z` | 41 | 0.405 | 25 | 76% |
| `confirm-20261003` | 40 | 0.021 | 14 | 80% |
| `holdout-20260916` | 38 | 0.019 | 15 | 92% |

**Analysis.** On the two large runs, the halves did not correlate. The differences between heroes are mostly noise, and the per-hero labels are not reliable.

**Second hypothesis.** A hierarchical estimate predicts the other half better than the build's own result.
The estimate moves each even-half coefficient toward the precision-weighted mean of all heroes.
The size of the move comes from the variance between heroes beyond the noise, estimated from the even half only. The prediction was fixed before the calculation.

| Run | Mean squared error, own result | Hierarchical estimate | Mean of all heroes |
| --- | --- | --- | --- |
| `20261012T233433Z` | 0.104 | 0.076 | 0.085 |
| `confirm-20261003` | 0.123 | 0.075 | 0.049 |
| `holdout-20260916` | 0.044 | 0.031 | 0.031 |

The hierarchical estimate was better than the own result on all three runs. The mean of all heroes was better on two runs, which agrees with small real differences between heroes.

**Decision.** Set the label from the hierarchical estimate, with separate pools for main builds and additional builds.
Keep the own result in the catalog field `hero_estimate`.
On the holdout run, 34 of 38 main builds became `strong`. On the short run `20261012T233433Z`, the estimated variance between heroes was larger, and 10 main builds stayed `limited`.

## E18: the effect term in each game phase

**Hypothesis.** Item choices matter less in the lane phase, so adoption alone is as good as the installed score rule at 9 minutes.

**Method.** `compare_scoring_by_landmark` assembles each hero's build from development matches with the rules `inf` and `0.05`.
It tests the builds of each rule, pooled over heroes, separately at each test landmark.

**Result.** Each cell gives the agreement coefficient for the rules `inf` and `0.05`.

| Landmark | `holdout-20260916` | `confirm-20261003` | `20260913T235155Z` |
| --- | --- | --- | --- |
| 9 minutes | 0.069, 0.133 | 0.060, 0.167 | 0.010, 0.092 |
| 15 minutes | 0.033, 0.089 | 0.025, 0.069 | 0.004, 0.089 |
| 20 minutes | 0.054, 0.179 | 0.092, 0.227 | 0.039, 0.191 |
| 25 minutes | −0.027, 0.194 | 0.000, 0.265 | −0.009, 0.186 |
| 30 minutes | 0.069, 0.316 | 0.030, 0.264 | 0.024, 0.259 |

The standard errors were from 0.016 to 0.059.

**Analysis.** The installed rule was better at each landmark on each run, also at 9 minutes. Its advantage grew in later phases.
Adoption alone had almost no held-out signal after 15 minutes.

**Decision.** Keep one effect scale for all phases.

## E19: the amount of match data

**Hypothesis.** More development matches give better builds. Thus, a sync soon after a patch gives weaker builds.

**Method.** `compare_training_fractions` keeps the earliest fraction of the development matches, by match identifier.
It estimates the item effects and assembles the builds from that fraction. All fractions use the same test matches and the installed score rule.

**Result.** Each cell gives the pooled agreement coefficient. The standard errors were from 0.0097 to 0.0104.

| Run | 10% | 25% | 50% | 100% |
| --- | --- | --- | --- | --- |
| `holdout-20260916` | 0.164 (7,098 matches) | 0.117 | 0.104 | 0.124 (70,973 matches) |
| `20260913T235155Z` | 0.114 (6,633 matches) | 0.109 | 0.110 | 0.117 (66,323 matches) |

**Analysis.** Builds from about 7,000 matches tested as well as builds from ten times more matches. At this rank range, that is one to two days after a patch.
The ridge penalties of E2 keep the estimates stable with few matches. This test cannot show small differences.
The counter tests need more matches: E7 found stable results at about 18,000 matches.

**Decision.** No change. A sync one or two days after a patch gives builds of full test quality.

## E20: armor penetration against enemy armor

**Hypothesis.** Armor penetration items win more when the enemy team owns more armor of the matching type.

**Method.** `estimate_enemy_item_counters` ran two tests on five runs, with anti-heal as the negative control. The predictions were fixed before the test.

1. Weapon penetration (Bullet Resist Shredder, Armor Piercer, and Hunter's Aura) against the enemy share of the six weapon defense items of E6.
2. Spirit penetration (Mystic Vulnerability and Escalating Exposure) against the enemy share of Spirit Shielding, Spirit Resilience, Enchanter's Emblem, Witchmail, and Diviner's Kevlar.

**Result.** The table gives the z values at 20 and 30 minutes on the runs `20260913T235155Z`, `20261003T172322Z`, `20261012T233433Z`, `confirm-20261003`, and `holdout-20260916`, in this order.

| Test | z values | Positive |
| --- | --- | --- |
| Weapon penetration | −0.3, −2.4, −0.0, 0.9, −1.9, −1.1, 0.7, −1.1, −0.0, −0.3 | 2 of 10 |
| Control | 0.9, 1.2, −0.7, 0.3, 1.6, −0.7, −0.0, 0.4, 1.4, 1.2 | 7 of 10 |
| Spirit penetration | 0.5, −0.3, −1.4, −1.3, −2.1, −1.0, 1.3, 0.6, −0.6, −1.9 | 3 of 10 |
| Control | −0.5, 0.4, 0.8, −1.0, 0.3, −0.4, −0.9, 1.2, 1.2, 1.3 | 6 of 10 |

**Analysis.** Neither penetration group won more against armored enemies. The tendency was slightly negative. The controls showed no effect.
A possible cause is that players buy armor when they are behind, so armor-heavy enemy teams are often weaker than their net worth shows. The data cannot separate this cause from others.

**Decision.** Do not add a penetration panel.

## E21: the signal of the situational items

**Hypothesis.** The situational items of TIER 1 to TIER 4 carry held-out win signal beyond MAIN CORE.

**Method.** `compare_situational_signal` assembles each hero's build from development matches.
For each test state, the base value is the CORE agreement, and the alternative value is the share of the hero's situational items that the player owns.
The pair model of E11 fits both values with the covariates. The prediction was a positive alternative coefficient.

**Result.**

| Run | CORE agreement | z | Situational share | z |
| --- | --- | --- | --- | --- |
| `20261012T233433Z` | +0.174 ± 0.030 | 5.9 | +0.756 ± 0.158 | 4.8 |
| `20261003T172322Z` | +0.058 ± 0.044 | 1.3 | +0.429 ± 0.225 | 1.9 |
| `20260913T235155Z` | +0.140 ± 0.015 | 9.3 | +0.515 ± 0.080 | 6.4 |
| `holdout-20260916` | +0.145 ± 0.016 | 9.3 | +0.520 ± 0.080 | 6.5 |
| `confirm-20261003` | +0.165 ± 0.022 | 7.5 | +0.690 ± 0.112 | 6.1 |

**Analysis.** The situational share added signal beyond CORE agreement on all five runs, and significantly on four.
The share counts items, not cost. The net worth covariate removes most, but not necessarily all, of the wealth that more items can show.

**Decision.** Keep the situational rule.

## E22: build stability

**Hypothesis.** The effect term makes builds less stable, because effect estimates are noisier than adoption.

**Method.** `measure_build_stability` splits the development matches at their median identifier.
It assembles each hero's build from each half and measures the Jaccard overlap of the two CORE item sets and the agreement of the key items.

**Result.** Each cell gives the mean CORE overlap over heroes.

| Run | `inf` | 0.1 | 0.05 |
| --- | --- | --- | --- |
| `holdout-20260916` | 0.866 | 0.689 | 0.556 |
| `20260913T235155Z` | 0.849 | 0.675 | 0.586 |
| `confirm-20261003` | 0.857 | 0.618 | 0.476 |

With the scale 0.05, the key item was the same for 15 to 23 of 38 or 39 heroes.

**Analysis.** The effect term causes most of the change between the halves. There is a trade-off between the win signal of E14 and stability.
E19 found that small samples give builds of similar test quality. Thus, many builds of similar quality exist, and small differences in the estimates select between them.
The halves share no matches. Two syncs of the same patch share most of their matches, because each sync uses all matches since the patch start. Thus, the change between such syncs is smaller than this test shows.

**Decision.** Keep the scale 0.05. If stability between syncs becomes more important than the win signal, the scale 0.1 is a middle choice.

## E23: an uncertainty weight in the item score

**Hypothesis.** Noisy effect estimates cause the instability of E22. A score with the lower bound `effect − k × standard error` makes builds more stable without a loss of held-out signal.

**Method.** Each hero model gave the standard error of each item effect from its penalized Hessian.
The rules `0.05:0:1` and `0.05:0:2` used k = 1 and k = 2. `compare_item_scoring` measured the pooled signal, and `measure_build_stability` measured the CORE overlap between halves.
The predictions were a higher overlap than k = 0 on each run and a coefficient within one standard error of k = 0. The code is not in the repository, because the decision was negative.

**Result.**

| Run | CORE overlap, k = 0, 1, 2 | Pooled coefficient, k = 0, 1, 2 |
| --- | --- | --- |
| `holdout-20260916` | 0.556, 0.575, 0.594 | 0.124, 0.128, 0.108 |
| `20260913T235155Z` | 0.586, 0.597, 0.627 | 0.117, 0.105, 0.110 |
| `confirm-20261003` | 0.476, 0.490, 0.513 | 0.139, 0.127, 0.144 |

The standard errors of the coefficients were from 0.0096 to 0.0143.

**Analysis.** Both predictions held, but the stability gain was only 0.01 to 0.04. Adoption alone had an overlap near 0.86.
Thus, uncertain effects cause little of the instability. Near ties between items of similar value cause most of it.

**Decision.** Do not add the uncertainty weight. The small gain does not justify the extra code and computation.

## E24: the build change between two syncs of one patch

**Question.** How much does a build change between two syncs of the same patch? A later sync uses all matches of the earlier sync and more.

**Method.** `measure_build_stability` in cumulative mode compares the build from the first half of the development matches with the build from all development matches.

**Result.**

| Run | CORE overlap, `inf` | CORE overlap, 0.05 | Same key item, 0.05 |
| --- | --- | --- | --- |
| `holdout-20260916` | 0.904 | 0.709 | 26 of 38 |
| `20260913T235155Z` | 0.896 | 0.689 | 22 of 38 |
| `confirm-20261003` | 0.939 | 0.638 | 29 of 39 |

**Analysis.** With the installed rule, about 30% of the CORE items and one key item in four change between such syncs.
A rule that prefers the items of the previous build of the same patch could reduce this change. It would reduce the win signal by design, and it needs the previous catalog at each sync.

**Decision.** No change. The owner decides whether stability between syncs is a goal.

## E25: a second confirmation on new matches

**Purpose.** E17 and E21 came after the confirmation of E15. A second set of new matches tests them and repeats two earlier results.

**Method.** The run `confirm-20260913` used the patch of 2026-08-22 from 2026-09-13 23:52, the end of run `20260913T235155Z`, to 2026-09-16 22:41, the start of the next patch.
It had 17,160 matches and 205,920 player matches. These predictions were stated before the extraction:

1. Q1: builds with the effect scale 0.05 add a positive coefficient beyond builds with the scale 0.1 (E14).
2. Q2: the situational share adds a positive coefficient beyond CORE agreement (E21).
3. Q3: on split halves, the hierarchical estimate has a lower mean squared error than the build's own result (E17).
4. Q4: the weapon defense and anti-heal groups have positive production coefficients at 20 and 30 minutes.

**Result.**

| Prediction | Result | Status |
| --- | --- | --- |
| Q1 | +0.227 ± 0.063, z = 3.6 | Confirmed |
| Q2 | +0.355 ± 0.156, z = 2.3 | Confirmed |
| Q3 | Correlation of halves 0.028. Error 0.153 for the own result, 0.071 for the hierarchical estimate, and 0.052 for the mean of all heroes | Confirmed |
| Q4 | Weapon defense z = 1.7 and 1.6. Anti-heal z = 0.5 and 1.5 | Confirmed |

Spirit defense had z = 1.3 and 2.3. It was positive again after the zero result of E15.

**Decision.** No change. The results of E14, E17, E21, and the counter groups held on a second set of new matches.

## E26: the majority imbue target

**Hypothesis.** Players who imbue the majority ability of an item win at least as often as players who imbue another ability on the same item.
The build selects the majority target by count, not by wins, so this test is not circular.

**Method.** A query used the first purchases with an imbue target, for each hero and item with a majority target of at least 20 observations.
It divided the buyers of each hero and item into fifths by net worth at the purchase. Each fifth needed 20 buyers in each group.
The query pooled the win rate differences of the cells by inverse variance.

**Result.**

| Run | Cells | Majority buyers | Other buyers | Difference | z | Positive cells |
| --- | --- | --- | --- | --- | --- | --- |
| `holdout-20260916` | 500 | 691,369 | 168,479 | +0.0018 ± 0.0015 | 1.2 | 244 |
| `20260913T235155Z` | 541 | 847,160 | 193,356 | −0.0003 ± 0.0014 | −0.2 | 282 |
| `confirm-20261003` | 404 | 336,463 | 93,894 | +0.0060 ± 0.0020 | 3.0 | 221 |
| `confirm-20260913` | 304 | 91,273 | 29,476 | +0.0065 ± 0.0036 | 1.8 | 158 |
| `20261012T233433Z` | 298 | 159,280 | 43,053 | +0.0033 ± 0.0029 | 1.1 | 140 |

**Analysis.** The majority target won at least as often on each run, with a small advantage on four runs.
The comparison adjusts only for net worth at the purchase, so it remains observational.

**Decision.** Keep the majority imbue rule.

## E27: hero-specific item effects

**Hypothesis.** Hero-specific item effects add no predictive value beyond the global model. If true, the model can drop the hero level.

**Method.** `compare_effect_models` compared the design `200:300` with `200:1e9` and `200:3000` on six runs.
A hero penalty of 10⁹ gives each hero the global item effects. Each hero model keeps its own intercept and covariates in all designs.

**Result.** Each value is the log loss difference to the design `200:300`.

| Run | Global item effects only | Hero penalty 3000 |
| --- | --- | --- |
| `20261012T233433Z` | +0.000303 ± 0.000088 | +0.000191 ± 0.000069 |
| `20261003T172322Z` | +0.000135 ± 0.000086 | +0.000092 ± 0.000073 |
| `20260913T235155Z` | +0.000225 ± 0.000053 | +0.000077 ± 0.000039 |
| `holdout-20260916` | +0.000436 ± 0.000050 | +0.000202 ± 0.000035 |
| `confirm-20261003` | +0.000654 ± 0.000079 | +0.000396 ± 0.000059 |
| `confirm-20260913` | +0.000117 ± 0.000085 | +0.000059 ± 0.000070 |

**Analysis.** Global item effects alone predicted worse on all six runs, by up to 8.3 standard errors. The hero penalty 300 was better than 3000 on all runs.
Each hero-specific deviation is noisy (E3), but together they improve the predictions.

**Decision.** Keep the hero level with the penalty 300.

## E28: a fifth patch

**Purpose.** All earlier tests used four patches. A fifth patch tests whether the results hold for another game version.

**Method.** The run `patch-20260812` used the patch of 2026-08-12 from 2026-08-13 to 2026-08-16. It had 23,060 matches and 276,720 player matches. No earlier test used this patch.
These predictions were stated before the extraction:

1. The penalties 200 and 300 give a lower log loss than 5 and 100 (E2).
2. Builds with the scale 0.05 add a positive coefficient beyond builds with 0.1 (E14).
3. The situational share adds a positive coefficient beyond CORE agreement (E21).
4. Global item effects alone predict worse than the hero models (E27).
5. The hierarchical label estimate has a lower error on split halves than the own result (E17).
6. The weapon defense group has positive production coefficients at 20 and 30 minutes (E6).

**Result.**

| Prediction | Result | Status |
| --- | --- | --- |
| 1 | −0.000271 ± 0.000072 against 5 and 100 | Confirmed |
| 2 | +0.080 ± 0.047, z = 1.7 | Confirmed |
| 3 | +0.572 ± 0.144, z = 4.0 | Confirmed |
| 4 | Global effects alone: +0.000143 ± 0.000076 against the hero models | Confirmed (1.9 standard errors) |
| 5 | Error 0.174 for the own result and 0.119 for the hierarchical estimate. Correlation of halves 0.06 | Confirmed |
| 6 | z = 1.1 and 2.5 | Confirmed |

Spirit defense had z = 0.5 and 1.2. Anti-heal had z = 2.6 and 0.1.
A second comparison with the hero models as the first design gave the standard error of prediction 4.

**Decision.** No change. The main results held on a fifth patch.

## E29: calibration of the counter test errors

**Hypothesis.** The match-clustered standard errors of the counter test are correct. If true, the z values of a test without a real relation follow a standard normal distribution.

**Method.** `measure_counter_placebo` computes the enemy spirit and sustain conditions of each team. It then moves the conditions of each team to another team in a fixed pseudo-random order, which removes any real relation.
It repeats the production counter model 20 times for each run. Each repetition gives 12 z values: three groups, two conditions, and two phases.

**Result.**

| Run | z values | Mean | Standard deviation | Beyond ±2 | Beyond ±3 |
| --- | --- | --- | --- | --- | --- |
| `holdout-20260916` | 240 | −0.082 | 0.943 | 3.8% | 0.0% |
| `confirm-20261003` | 240 | 0.036 | 1.054 | 5.4% | 0.4% |

For a standard normal distribution, 4.6% of the values are beyond ±2 and 0.3% beyond ±3.

**Analysis.** The placebo z values agree with a standard normal distribution. The standard errors are correct, so the z values of E6, E9, and the confirmations have their stated meaning.

**Decision.** No change.

## E30: a flaw in the pooled tests and its correction

**Finding.** A placebo for the paired test of E14 moved the alternative agreements between test states of the same hero and landmark.
Without a real relation, the z values should have a mean near 0. On `holdout-20260916`, 20 repetitions had a mean z of −4.52.

**Cause.** The pooled models had no hero terms. A difference between heroes, for example a lower win rate for heroes with high agreement, appeared as an agreement effect.
This flaw affected the pooled models of E0, E11, E14, E16, E18, E19, and E21. The per-hero tests of production use one hero each, so the flaw did not affect them.

A second problem affected all agreement tests. The plain standard error treated the landmarks of one player as independent, but they share one result.
For the per-hero tests of `holdout-20260916`, the match-clustered errors were 1.18 to 1.76 times the plain errors, with a mean of 1.50.

**Correction.** The pair model now has one indicator for each hero and landmark. The pooled evaluation has one indicator for each build and landmark.
All agreement tests now use match-clustered standard errors.
With the correction, 20 placebo repetitions had mean z values of −0.04 and −0.18 and standard deviations of 1.10 and 0.92 on two runs.

**Repeated tests.** The table gives the z values of the alternative on seven runs, in the order `20261012T233433Z`, `20261003T172322Z`, `20260913T235155Z`, `holdout-20260916`, `confirm-20261003`, `confirm-20260913`, and `patch-20260812`.

| Test | z values | Result |
| --- | --- | --- |
| E14: scale 0.05 beyond 0.1 | 1.3, 2.3, 8.3, 5.7, 4.4, 4.2, 1.5 | Holds |
| E21: situational share beyond CORE | 4.3, 3.3, 6.1, 5.9, 2.3, 1.6, 3.9 | Holds |
| E11: variant agreement beyond main | 1.0, 1.5, 0.8, 1.0, 1.4, 1.7, 1.3 | Reverses: positive on all runs |
| E16: 3% adoption floor beyond no floor | 1.9, 1.3, 1.6, 1.0, 0.6, 1.3, 2.8 | Reverses: positive on all runs |

E17 repeated with clustered errors on five runs. The estimated variance between heroes was 0 on three runs.
The hierarchical estimate had a lower error than the own result on all five runs, for example 0.053 against 0.153 on `confirm-20260913`.

E18 held: the rule 0.05 had a higher agreement coefficient than adoption alone at each landmark on three runs.

E19 reversed. More matches gave better builds:

| Run | 10% | 25% | 50% | 100% |
| --- | --- | --- | --- | --- |
| `holdout-20260916` | 0.165 | 0.180 | 0.202 | 0.205 |
| `20260913T235155Z` | 0.143 | 0.139 | 0.145 | 0.199 |

The standard errors were near 0.018.

**Decisions.**

1. Add the 3% adoption floor to the installed score rule. An item needs this adoption to enter CORE.
2. Keep the additional builds. They add a small positive signal beyond the main build.
3. Change the advice: builds improve with more matches, so sync again later in a patch.
4. Keep the scale 0.05, the situational rule, and the hierarchical labels.

The earlier entries keep their original text as a record. This entry corrects them where it states so.

## E31: counter effects within each hero

**Hypothesis.** The counter effects of E6 and E9 are not hero matchup effects. For example, heroes that often buy armor could do well against some enemy compositions for another reason.

**Method.** `fit_group_interactions` has an option for hero terms: one indicator for each hero, and one hero term for each condition.
With these terms, the group terms compare players of the same hero. `measure_counter_windows` with one window and the option `hero-terms` measured each run.
The prediction was that the weapon defense and anti-heal groups keep positive coefficients at 20 and 30 minutes on most runs.

**Result.** Each group has 14 cells: seven runs and two phases. The pooled z combines the cells by inverse variance. The two phases of a run share matches, so these z values are too large.

| Group | Hero terms: positive cells | Pooled z | No hero terms: positive cells | Pooled z |
| --- | --- | --- | --- | --- |
| Weapon defense | 14 | 10.7 | 14 | 10.0 |
| Spirit defense | 14 | 7.7 | 12 | 7.4 |
| Anti-heal | 10 | 5.3 | 14 | 6.7 |

**Analysis.** The armor effects stayed or grew within each hero. Hero matchups do not explain them. The anti-heal effect became slightly weaker but stayed positive.

**Decision.** Use the hero terms in production. On `holdout-20260916`, the production evidence was weapon defense z = 5.2 and 5.0, spirit defense z = 4.0 and 4.1, and anti-heal z = 1.8 and 2.2.
The E7 rule with hero terms kept every panel in 5 windows of `holdout-20260916` and 12 windows of `20260913T235155Z`. The lowest z value of a group in a window was −1.06.

## E32: the effect scale with the adoption floor

**Hypothesis.** E14 stopped at the scale 0.05, because smaller scales put rare items in CORE. The 3% floor of E30 prevents rare items.
Thus, with the floor, the scale 0.025 adds signal beyond 0.05. The rule before the test was to adopt 0.025 only if it is positive on all seven runs, because smaller scales cost stability (E22).

**Method.** `compare_scoring_pair` with the corrected pair model of E30 compared `0.05:0.03` (base) and `0.025:0.03` (alternative).
`measure_build_stability` in cumulative mode measured the change between syncs.

**Result.**

| Run | 0.025 beyond 0.05 | z |
| --- | --- | --- |
| `20261012T233433Z` | +0.130 ± 0.065 | 2.0 |
| `20261003T172322Z` | +0.135 ± 0.073 | 1.9 |
| `20260913T235155Z` | +0.110 ± 0.031 | 3.5 |
| `holdout-20260916` | +0.160 ± 0.026 | 6.1 |
| `confirm-20261003` | +0.080 ± 0.042 | 1.9 |
| `confirm-20260913` | +0.171 ± 0.061 | 2.8 |
| `patch-20260812` | +0.144 ± 0.052 | 2.8 |

| Run | CORE overlap between syncs, 0.05 | 0.025 |
| --- | --- | --- |
| `holdout-20260916` | 0.708 | 0.629 |
| `20260913T235155Z` | 0.704 | 0.663 |
| `confirm-20261003` | 0.663 | 0.626 |

**Analysis.** The scale 0.025 added signal on all seven runs. It reduced the CORE overlap between syncs by 0.04 to 0.08.
The signal keeps rising with smaller scales. A further search on the same runs would fit their specific matches, and each step costs stability.

**Decision.** Use the scale 0.025 with the 3% floor. Stop the scale search. A later search needs new matches.

## E33: the final score rule against the original rule

**Question.** How much do the score rule changes of this research improve the builds together?

**Method.** `compare_scoring_pair` with the corrected pair model compared the original rule `0.1` without a floor (base) and the final rule `0.025:0.03` (alternative).
Both use the penalties of E2, so this test covers the score rule changes only.

**Result.**

| Run | Original rule | z | Final rule | z |
| --- | --- | --- | --- | --- |
| `20261012T233433Z` | +0.035 ± 0.043 | 0.8 | +0.109 ± 0.044 | 2.5 |
| `20261003T172322Z` | +0.033 ± 0.060 | 0.5 | +0.170 ± 0.061 | 2.8 |
| `20260913T235155Z` | +0.040 ± 0.021 | 1.9 | +0.176 ± 0.021 | 8.4 |
| `holdout-20260916` | +0.072 ± 0.022 | 3.4 | +0.176 ± 0.022 | 8.1 |
| `confirm-20261003` | +0.072 ± 0.030 | 2.4 | +0.132 ± 0.031 | 4.2 |
| `confirm-20260913` | +0.029 ± 0.048 | 0.6 | +0.238 ± 0.052 | 4.6 |
| `patch-20260812` | +0.020 ± 0.043 | 0.5 | +0.152 ± 0.044 | 3.4 |

**Analysis.** The final rule added signal beyond the original rule on all seven runs. The original rule added much less beyond the final rule.

**Decision.** No change. This entry measures the combined result.

## E34: calibration of the per-hero build test

**Hypothesis.** After E30, the match-clustered standard errors of the per-hero build test are correct.

**Method.** `measure_label_placebo` assembles each hero's build from development matches.
For each hero and repetition, it moves the agreements between test states of the same landmark in a fixed pseudo-random order, which removes any real relation.
It then fits the per-hero test model of production. Five repetitions ran for each hero.

**Result.**

| Run | z values | Mean | Standard deviation | Beyond ±2 |
| --- | --- | --- | --- | --- |
| `holdout-20260916` | 190 | 0.035 | 0.971 | 5.3% |
| `confirm-20261003` | 200 | 0.012 | 1.030 | 4.0% |

**Analysis.** The z values agree with a standard normal distribution. The plain errors before E30 were about 1.5 times too small, which would give a standard deviation near 1.5.

**Decision.** No change. The confidence labels use correct standard errors.

## E35: the rejected counter groups within each hero

**Question.** E10 and E20 used models without hero terms. Do debuff removal or armor penetration become counter groups within each hero?

**Method.** `estimate_enemy_item_counters` with the option `hero-terms` repeated the tests of E10 and E20 on seven runs, at 20 and 30 minutes.

**Result.** Each test has 14 cells. The pooled z combines the cells by inverse variance, so it is too large in size.

| Test | Positive cells | Pooled z | Range of z |
| --- | --- | --- | --- |
| Debuff removal against crowd control | 4 | −2.1 | −2.2 to 1.1 |
| Weapon penetration against weapon defense | 7 | −0.4 | −2.2 to 1.8 |
| Spirit penetration against spirit defense | 4 | −0.9 | −1.8 to 1.5 |

**Analysis.** None of the groups won more against its condition within each hero. Debuff removal stayed negative.

**Decision.** No panels for these groups. The decisions of E10 and E20 stand.

## E36: the signal of the key item

**Hypothesis.** The description says "Play around" the key item. Thus, owning the key item at 20 or 30 minutes predicts winning beyond CORE agreement.

**Method.** `compare_key_item_signal` uses the corrected pair model of E30. The base value is the CORE agreement. The alternative value is 1 when the player owns the key item.

**Result.**

| Run | CORE agreement z | Key item coefficient | z |
| --- | --- | --- | --- |
| `20261012T233433Z` | 3.5 | +0.054 ± 0.027 | 2.0 |
| `20261003T172322Z` | 4.5 | −0.049 ± 0.035 | −1.4 |
| `20260913T235155Z` | 9.6 | −0.027 ± 0.015 | −1.8 |
| `holdout-20260916` | 11.0 | −0.023 ± 0.015 | −1.6 |
| `confirm-20261003` | 6.2 | +0.009 ± 0.019 | 0.5 |
| `confirm-20260913` | 4.6 | −0.006 ± 0.029 | −0.2 |
| `patch-20260812` | 5.4 | +0.005 ± 0.025 | 0.2 |

**Analysis.** The key item added no signal beyond CORE agreement. The complete build carries the signal, not one item.
The key item remains useful as a name and as a power spike in the description, but it is not a separate win claim.

**Decision.** No code change. Do not describe the key item as a cause of wins.

## E37: the gate that rejects additional builds

**Hypothesis.** Heroes with several known play styles, such as Ivy, McGinnis, and Viscous, lose their additional builds at the separation rule, and a lower cost share would restore them.

**Method.** `explain_variant_candidates` reports, for every Tier 3 or Tier 4 item of every hero, the first selection gate that rejects it, its separation from the main build, and the production re-check. The data is run `20261108T013049Z`: the patch of 2026-11-05, three days of matches, 341,148 player matches, 42 heroes. The example takes the cost share and the distinct item count as arguments.

**Result.** Of 3961 candidates, 3457 failed the support gate, 167 did not keep their key item in CORE, 244 were similar, and 35 were selected in development. Among the assembled candidates, no separation fell between 0 and 0.30: 233 were exactly 0, which the count rule gives when a build has fewer than two expensive items that the other lacks, and 57 were at or above 0.30. The cost share decided no rejection. Ivy, McGinnis, and Viscous had one build each; their candidates all had separation 0.

| Rule | Heroes with an additional build | Additional builds | Separations between 0 and 0.30 |
| --- | --- | --- | --- |
| 2 distinct items, 0.30 | 12 | 13 | 0 |
| 1 distinct item, 0.30 | 31 | 37 | 39 |
| 1 distinct item, 0.15 | 33 | 43 | 39 |

With one distinct item, Ivy and McGinnis got Greater Expansion builds, and Viscous got Superior Duration and Mystic Reverb builds. The 37 additional builds spread over 20 key items, with Superior Duration and Stamina Mastery four times each.

Steam backups show that the current rule gave McGinnis two builds, Ivy two, and Viscous three on 2026-10-21, with 12 days of matches. The later syncs, each two or three days into a patch, gave one build each. More matches give more distinct strategies (E19).

**Decision.** Add `--variant-distinct-items` and `--variant-separation` with the tested defaults 2 and 0.30. The catalog records other values. A change of the defaults needs this test on a second patch.

## E38: melee items against airborne enemy heroes

**Hypothesis (owner).** Melee items win less against enemy teams with Vindicta, Grey Talon, Lash, and Celeste.
These heroes fight from the air or from long range, so melee hits are more difficult.
If true, a build with melee items in CORE needs a note for these matchups.

**Method.** `estimate_enemy_hero_counters` fits the counter model of E31 at 20 and 30 minutes with all matches and hero terms.
The condition is the number of the four heroes in the enemy team, standardized within the phase. The model also adjusts for the enemy spirit share.
The groups were fixed before the test:

1. Melee: Melee Lifesteal, Melee Charge, Lifestrike, Crushing Fists, and Spirit Strike.
2. Close range: Close Quarters and Point Blank.
3. Control: the anti-heal group of E9.

The data is run `fresh-20261123`: the patch of 2026-11-05 with 18 days of matches.
The even and odd match identifiers give two independent halves. A placebo moves the enemy teams to other teams at random, as in E29.

**Prediction.** The melee and close range coefficients are negative at both phases. The control is within ±2 standard errors.

**Decision rule.** A matchup note is added to builds with two or more melee items in CORE only when all of these conditions are true:

1. The melee coefficient is negative at both phases, with z ≤ −2 at one phase or more.
2. The melee coefficient is negative at both phases in each match half.
3. The control has |z| < 2 at both phases.
4. The placebo z values have a standard deviation from 0.8 to 1.2.

Otherwise, no note is added.
Two analyses give information only and cannot change the builds: the test on Viscous players alone, and a screen of each enemy hero alone with the correlation of the match halves.

**Result.** Each cell gives the coefficient per owned item and standard deviation of the condition, with z.

| Matches | Group | 20 minutes | 30 minutes |
| --- | --- | --- | --- |
| All (2,390,169 and 1,889,843 states) | Melee | +0.003 ± 0.004, z = 0.7 | −0.004 ± 0.006, z = −0.6 |
| All | Close range | −0.013 ± 0.006, z = −2.1 | −0.011 ± 0.008, z = −1.4 |
| All | Control | +0.006 ± 0.004, z = 1.8 | +0.004 ± 0.004, z = 1.0 |
| Even half | Melee | z = 0.4 | z = −0.9 |
| Odd half | Melee | z = 0.6 | z = 0.0 |
| Viscous only (29,853 and 23,988 states) | Melee | −0.002 ± 0.016, z = −0.1 | −0.023 ± 0.024, z = −1.0 |

The screen tested each enemy hero alone, with a raw count condition, on all matches: 44 enemy heroes, 3 groups, and 2 phases.

| Group | z values | Standard deviation | Beyond ±2 | Beyond ±3 |
| --- | --- | --- | --- | --- |
| Melee | 88 | 0.96 | 4 | 1 |
| Close range | 88 | 1.16 | 14 | 3 |
| Control (anti-heal) | 88 | 1.31 | 12 | 6 |

For a standard normal distribution, about 4 of 88 values are beyond ±2.
The correlation of the even and odd match halves over the 88 coefficients of each group was −0.17 for melee, 0.28 for close range, and 0.28 for anti-heal. The standard error of a correlation of 88 pairs is about 0.11.
In the screen, anti-heal won more against Victor (z = 4.3), Yamato (4.0), Kelvin (3.6), Billy (3.4), and Abrams (3.0) at 20 minutes. Close range won more against Abrams (3.6) and Venator (3.6).

**Analysis.** Melee items did not win less against the four heroes, in all matches, in each half, or for Viscous alone. The 95% interval of the melee coefficient at 30 minutes is −0.015 to +0.008 log-odds per item, which is very small.
The first condition of the decision rule failed, so the placebo did not run.
The close range prediction held weakly: the coefficient was negative in all six cells of the stated test, but z reached −2 only once (−2.1 at 20 minutes, all matches). The decision rule did not use this group.
The screen found no enemy hero against which melee items win less or more, and the melee halves did not correlate. The data has enough matches to find matchup effects: the anti-heal and close range groups had more large z values than chance gives, and their halves correlated.
The anti-heal result agrees with the kits of these heroes, which heal themselves. The screen is information only, with many tests, so a new test with a stated prediction must confirm it.

**Decision.** No matchup note. A melee build is not weaker against Vindicta, Grey Talon, Lash, and Celeste in this data.
A later entry can test the anti-heal group against an enemy condition from hero kits, with a stated hero list.

## E39: the contrast of each additional build with the main build

**Question.** Does a hero have a best build that the data can find? The owner reports that some additional builds are weak.

**Method.** `compare_variant_contrasts` selects the additional builds from development matches, as production does.
At each test state, the items of the two phase sets are shared, main-only, or variant-only.
The model uses the owned cost share of each part. Its contrast coefficient is the log-odds change when the player owns the variant-only items instead of the main-only items.
The model has the covariates and the landmark terms of the build test. The standard errors treat each match as one cluster.
The test uses run `patch-20261105` (6 days) and run `fresh-20261123` (18 days). Their test folds do not share matches.
The rule with one distinct item gives more additional builds, and thus more power. The rule with two distinct items is the installed rule.
A placebo moves the contrast values between test states of the same landmark.

**Prediction.** E17 found that per-build results do not repeat between match halves. Thus, the contrasts of the even and odd halves do not correlate.

**Decision rule.**

1. The contrasts replicate when the correlation of the halves is above 0.3 on both runs and the placebo z values have a standard deviation from 0.8 to 1.2.
2. If they replicate, order the builds of each hero by the contrast, and remove an additional build with a contrast z ≤ −2.
3. If they do not replicate, keep the main build first and do not rank or remove builds by their own test.

The main build uses all players of the hero, and an additional build uses only the players who own its key item. The description can state this fact without a test.

**Result.**

| Run | Rule | Builds | Contrast z standard deviation | Placebo z standard deviation | Correlation of halves | Weighted mean contrast |
| --- | --- | --- | --- | --- | --- | --- |
| `patch-20261105` | 1 item | 68 | 1.05 | 0.99 | 0.08 | −0.007 ± 0.017 |
| `patch-20261105` | 2 items | 34 | 1.14 | 1.02 | 0.11 | −0.006 ± 0.023 |
| `fresh-20261123` | 1 item | 67 | 1.72 | 0.97 | 0.41 | +0.015 ± 0.010 |
| `fresh-20261123` | 2 items | 26 | 1.79 | 0.99 | 0.33 | +0.013 ± 0.018 |

On `fresh-20261123` with one item, 9 contrasts had z below −2 and 8 had z above 2. The placebo gives about 1.5 of each.

**Analysis.** The placebo z values are standard normal on both runs, so the standard errors are correct.
On 6 days of matches, the contrasts did not correlate between the halves. On 18 days, they did, and their spread was much larger than the placebo spread.
Thus, real differences exist between the additional builds of a hero and its main build, but the test finds them only with enough matches.

**Decision.** The rule required a correlation above 0.3 on both runs. The 6-day run failed, so this entry does not change production.
E41 tests the new hypothesis that the contrast replicates with enough matches, on matches that no contrast test used.

## E40: the quality of more additional builds

**Hypothesis.** With one distinct item instead of two (E37), the additional builds still add a positive signal beyond the main build, as E30 found for the installed rule.

**Method.** `compare_variant_agreement` with the rule as an argument repeats the corrected test of E11 and E30 on runs `patch-20261105` and `fresh-20261123`.
The test fold of `fresh-20261123` contains matches from days 14 to 18 of the patch. E37 did not have these matches.
This is a confirmation on new matches, as in E15 and E25, not a second patch.

**Prediction.** The variant coefficient is positive on both runs with the one-item rule.

**Decision rule.** Change the default of `--variant-distinct-items` to 1 only when all of these conditions are true:

1. The variant coefficient with the one-item rule is positive on both runs, with z ≥ 2 on one run or more.
2. The precision-weighted mean contrast of E39 for the one-item rule is not below zero by two standard errors or more on either run.

Otherwise, keep the default. The next patch must repeat this test in both cases.

**Result.**

| Run | Rule | Heroes with additional builds | Main agreement | Variant agreement | z |
| --- | --- | --- | --- | --- | --- |
| `patch-20261105` | 1 item | 39 | +0.127 ± 0.034 | +0.107 ± 0.035 | 3.1 |
| `patch-20261105` | 2 items | 24 | +0.145 ± 0.036 | +0.076 ± 0.039 | 2.0 |
| `fresh-20261123` | 1 item | 38 | +0.036 ± 0.017 | +0.150 ± 0.018 | 8.4 |
| `fresh-20261123` | 2 items | 18 | +0.114 ± 0.020 | +0.049 ± 0.022 | 2.2 |

The weighted mean contrast of E39 with one item was −0.007 ± 0.017 (z = −0.4) and +0.015 ± 0.010 (z = 1.5).

**Analysis.** With one distinct item, the additional builds of more heroes added a positive signal beyond the main build on both runs, and more than with two items. Both conditions of the decision rule are true.
The sum of the main and variant coefficients is almost the same for both rules: 0.036 + 0.150 and 0.114 + 0.049 on `fresh-20261123`. Thus, much of the z of 8.4 comes from two similar agreements that share their weight differently.
The better support is the mean contrast of E39 and E41, which is near zero: −0.007, +0.015, and −0.022 ± 0.012 on the 12-day run of E41. On average, the additional builds of the one-item rule are as good as the main build.

**Decision.** Change the default of `--variant-distinct-items` to 1. On `fresh-20261123`, the installed builds increase from 54 to 76, for 42 heroes.
E37 required a second patch, and both runs are one patch. The owner asked for more build varieties, so the default changes on one patch. The next patch must repeat this test, and the owner can restore the earlier default.

## E41: the contrast of additional builds on a third run

**Hypothesis.** E39 found that the contrasts of additional builds replicate on 18 days of matches (halves correlation 0.41), but not on 6 days (0.08).
Thus, the contrast measures a real difference between builds when the run has enough matches.

**Method.** Run `mid-20261117` uses the patch of 2026-11-05 with matches to 2026-11-17T15:22:11Z, which is 12 days.
Its test fold contains matches from about days 10 to 12. No contrast test of E39 used these matches.
`compare_variant_contrasts` uses the rule with one distinct item, which E40 selects, and 20 placebo repetitions.

**Decision rule.** The contrast is a valid build test when all of these conditions are true:

1. The correlation of the halves is above 0.3.
2. The placebo z values have a standard deviation from 0.8 to 1.2.
3. The contrast z values have a standard deviation above 1.2.

If the contrast is valid, production makes these changes:

1. It removes an additional build with a contrast z of −2 or less. This build tests worse than the main build.
2. It labels an additional build with a contrast z of 2 or more as better than the main build.
3. The description of each additional build states the result of its contrast test.

The z threshold of the placebo gives about 2.3% false removals for each build without a real difference. A short run has large standard errors, so the gate removes few builds.
If the contrast is not valid, the Markdown file shows the contrast as information only.

**Result.** Run `mid-20261117` has 1,754,868 player matches.

| Contrast z values | Standard deviation | Beyond ±2 | Below −2 | Placebo z values | Placebo standard deviation | Correlation of halves |
| --- | --- | --- | --- | --- | --- | --- |
| 66 | 1.57 | 16 | 11 | 1320 | 0.98 | 0.33 |

The weighted mean contrast was −0.022 ± 0.012.

**Analysis.** All three conditions are true. The contrast replicated on matches that no earlier contrast test used.

**Decision.** Production tests each additional build against the main build with this contrast.
It removes an additional build with a contrast z of −2 or less and labels one with a contrast z of 2 or more as better.
On `fresh-20261123`, the gate removed 3 of 37 selected additional builds: McGinnis (z = −3.6), Lash (−3.1), and Warden (−2.7). Five additional builds of Bebop, Ivy, and Kelvin tested better than their main build.

## E42. CORE selection with a solver

**Hypothesis.** A solver can select CORE items that predict match results better than selection in item score order.

**Method.** An offline experiment used `microlp` 0.8.0 to maximize the total score of the owned items at each phase.
It used the production item score, median spend limit, and 12-item limit.
It kept positive-score items from the previous phase unless a selected upgrade used them as components.
It excluded simultaneous ownership of an upgrade and its direct components.
Each solve proved the maximum score within two seconds.

Both selectors used the development matches to select items.
The paired agreement model of E30 measured each selector's separate signal on held-out matches.
An additional comparison fit one agreement model per selector.
Each model fit on one half of the held-out matches and measured prediction error on the other half.
Match ID parity defined the two halves.
The comparison used the mean difference in log loss, a measure of prediction error. Lower loss is better.
The October run used the item catalog available from the API when it downloaded the historical matches.

**Decision rule.** Require lower held-out log loss on both patches before a production trial.

**Result.** A positive loss difference favors the solver. The standard error groups observations by match.

| Patch | Held-out states | Score order z | Solver z | Score order loss minus solver loss |
| --- | ---: | ---: | ---: | ---: |
| 2026-10-30 | 338,497 | 3.72 | 2.55 | −0.0000293 ± 0.0000293 |
| 2026-11-05 | 678,156 | 7.70 | 3.99 | −0.0000561 ± 0.0000257 |

**Decision.** Keep the production CORE selector. The solver added a separate signal, and score order gave lower prediction loss on both patches.

## E43. Inventory controls and purchase order on two patches

**Hypothesis.** Production can apply the inventory limits and measured purchase timing on both patches while retaining every active hero.

**Method.** Select 1,500 complete ranked matches per patch by the hash of the match ID.
Use the archived source rows for November 5 and November 28, 2026. Use Ritualist I through Eternus V.
Rebuild the extraction tables and fit the production models.
Use the first 1,200 matches by start time for development. Reserve the last 300 for evaluation.
Request development ability orders with the development cutoff.
Check the purchase net worth against the last preceding snapshot for 1,500 purchases per patch.

**Result.** The November 5 sample produced 48 builds. The November 28 sample produced 46 builds.
Both covered all 42 active heroes. All 3,000 purchase checks agreed.
All 94 CORE sequences respected the component, lane, and active-item limits.
The Steam descriptions named the key ability and item in every build.
The additional agreement coefficients were −0.483 ± 0.379 across six heroes and −1.058 ± 0.405 across three heroes, respectively.
The second sample showed a negative association for additional builds after adjustment for the main build.
Twelve permutations per tested hero gave 432 and 456 placebo z values.
Their means were 0.25 and 0.20. Their standard deviations were 1.07 and 1.05.

**Decision.** Apply the inventory limits, purchase timing, and statistical controls.
These samples establish coverage and exercise the selection rules. They do not establish a win rate improvement.

## E44. CORE purchase windows on two patches

**Hypothesis.** A left-to-right purchase plan can keep every CORE purchase within its observed net worth window.

**Method.** Generate both versions from the same matches for each patch. Use Ritualist I through Eternus V.
For each purchase, add its cost and credit its owned components once.
Carry forward the larger of the previous net worth, total spending, and the lower window limit.
Count a late purchase when that minimum exceeds the upper limit.
For the revised builds, also check the displayed targets, component order, inventory size, and active item count.

**Result.** Both versions covered all 42 heroes on both patches.

| Cohort start (UTC) | Ranked matches | Method | Builds | CORE purchases | Late purchases |
| --- | ---: | --- | ---: | ---: | ---: |
| 2026-11-28 | 4,998 | Phase order | 65 | 858 | 223 |
| 2026-11-28 | 4,998 | Purchase windows | 64 | 812 | 0 |
| 2026-11-30 | 25,534 | Phase order | 78 | 1,020 | 278 |
| 2026-11-30 | 25,534 | Purchase windows | 74 | 915 | 0 |

All 1,727 revised targets covered the cumulative purchase cost and fell within the measured window.
The revised McGinnis main build starts with Monster Rounds at 1,891 net worth.
Enchanter's Emblem follows at 7,203. Mystic Slow and Enduring Speed precede Escalating Exposure.

**Verification.** The McGinnis test first failed because Emblem preceded Monster Rounds.
The cost test first failed because two purchases required 6,400 souls before a 4,200 limit.
The display test first failed because rounding changed a measured window of 1,748–2,320 to 2k–3k.
All three tests passed after correction.

```bash
cargo test --locked -p deadlock-analysis --lib build_assembly::tests
cargo test --locked -p deadlock-guides --lib show_measured_window_endpoints
bash scripts/check_repository.sh
```

**Decision.** Use the affordable purchase sequence for MAIN CORE and for the phase inventories in the held-out test.

## E45. Released heroes in development and event items

**Hypothesis.** Two capture rules give wrong inputs. One rule omits heroes that players already use. The other rule accepts free event items as purchases.

**Method.** Use the public asset files and the ranked matches from November 30 to December 23, 2026. Use Ritualist I through Eternus V.
Compare the counted item cost with the net worth at 30 minutes in the test fold.
Then generate two catalogs from the same match cache. One uses the previous rules, and the other uses both new rules.

**Result.** Violet and Baba have the development state `release`, but the API also marks them as in development.
The first event match started on December 22. All 6,074 event matches of the first capture are in the test fold, which has 59,877 matches.

| Test matches | Players at 30 minutes | Mean net worth | Counted item cost | Cost without event items |
| --- | ---: | ---: | ---: | ---: |
| No event items | 473,484 | 33,438 | 29,821 | 29,821 |
| Event items | 75,984 | 33,023 | 38,742 | 28,854 |

With the previous rule, the counted item cost in event matches was higher than the net worth.

| Rules | Shop items | Heroes | Builds |
| --- | ---: | ---: | ---: |
| Previous | 225 | 42 | 79 |
| New | 156 | 44 | 91 |

The main builds of Violet and Baba have the `strong` label.
Their held-out agreement coefficients are 0.146 ± 0.072 and 0.432 ± 0.080.
The catalogs share 61 builds. CORE changed in 30 of them.
A control with the previous rules and 1.4% more matches changed CORE in 26 of 65 shared builds. Thus, most of the changes can be normal variation.
The pooled held-out coefficient of the shared builds was 0.134 ± 0.007 before and 0.132 ± 0.007 after.

**Decision.** Accept released heroes and exclude event items. The change corrects the inputs. It does not show better held-out results, and the new item cost also changes the held-out inputs.
The analysis keeps the event matches. The event can change the value of normal items, and this test did not measure that effect.
