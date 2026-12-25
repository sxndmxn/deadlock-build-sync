# Build method

## Overview

The analysis makes the builds in these steps:

1. Extract the ranked matches of the current patch and record each player's state at fixed landmark times. See [Data](#data).
2. Estimate how much each item adds to the win probability in similar game states, with strong shrinkage of rare and hero-specific values. See [Item effects](#item-effects).
3. Assemble MAIN CORE phase by phase from items that players use, tilted toward items that win more. See [Build assembly](#build-assembly).
4. Add situational TIER items and, for heroes with distinct item combinations, additional builds. See [Additional builds](#additional-builds).
5. Test the counter item groups on the run and add the VS panels that the run does not contradict. See [Counter panels](#counter-panels).
6. Test each build on held-out matches and set its confidence label with the evidence of all heroes. See [Evaluation](#evaluation).
7. Test each additional build against the main build. Compare [community builds](#community-builds) with the generated builds. Remove a build that tests worse, and mark the recommended build of each hero. See [Test against the main build](#test-against-the-main-build).

The [Research log](research-log.md) records the tests behind each value and each rejected idea.

## Decision

Make a build for every active hero. Hero coverage does not limit each hero to one build.
A hero with fewer than 100 matches at every phase has no hero model. Its build uses the item effects and the adoption of all heroes, with the `limited` label.
Choose each CORE item from two values: how many players at this rank own the item, and how much the item adds to the win probability in similar game states.
Test each build on held-out matches and show the result as a confidence label.
Do not skip a hero because its evidence is weak. Show weak evidence as `limited` confidence.

The method replaces the earlier admission method.
The earlier method tested exact sets of 6 to 8 core items.
Two days after a patch, it gave builds for 2 to 8 of 40 heroes.
Exact sets divide the data into small groups, and one failed test removed the complete hero.

## Build identity

Catalog schema 8 permits multiple builds for the same hero and requires item purchase counts.
It adds counter evidence to the catalog and counter panels to each build.
Each additional build has a stable `variant_id` with lowercase letters, digits, or hyphens.
The identifier has 1 to 80 characters. It does not depend on the title or catalog order.
Steam uses the hero ID and variant identifier to update each build separately.
Validation requires exactly one main build for each active hero.
It rejects duplicate identities and reserves the identifier `main`.
The hero's Markdown file contains all its catalog builds.

Catalog schema 14 uses method `purchase-windows-v3`. It records the observed CORE results in `evaluation.core_record`.
See [Observed CORE win rate](#observed-core-win-rate).

Catalog schema 13 uses method `purchase-windows-v2`.
Each available comparison records the distinct match counts in `main_contrast.support.main_matches` and `main_contrast.support.variant_matches`.
Older catalogs remain readable. A comparison without these counts cannot select the recommended build.

Catalog schema 12 uses method `purchase-windows-v1`. CORE items with measured windows include a `target_net_worth` in souls.
Schema 11 used method `inventory-effects-v1`. It introduced generic builds and permitted zero buyers on those builds.
Patch fingerprints include the title and start time. Regenerate artifacts that use the previous fingerprint.

Catalog schema 10 uses method `item-effect-contrasts-v1`. It adds `main_contrast` to each tested additional build and always records the selection rules in `rules`.
The reader accepts earlier catalog formats when their patch fingerprint validates. A schema 9 catalog without `rules` used two distinct items and a separation of 0.30.

A missing `variant_id` means `main`, which preserves existing Steam build identities.
Schema 5 remains readable when builds omit `variant_id`. Schema 6 remains readable with its variant identifiers.
Legacy catalogs without purchase counts show unavailable item rates.
Schema 7 with method `item-effect-variants-v2` remains readable without counter panels.
Schema 8 uses method `item-effect-counters-v1`.
The main build keeps its existing identity. Additional builds use `item-ITEM_ID` or `community-BUILD_ID` as their variant identifier.

## Data

The analysis extracts ranked matches from the public Deadlock data lake.
The default rank range is Ritualist I to Eternus V.
The default time range starts at the current patch.
Capture and resume apply the same lower bound at the rank reset.
The extractor retains revision keys for excluded players. A newer excluded revision supersedes an earlier eligible record.
It combines identical snapshot values and rejects conflicting net worth values for the same player and time.
A hero with purchases but no spirit items contributes zero to the team mean spirit share.
A hero is active when players can select it in the normal game mode and it is not disabled.
A hero that is in development is active only when its development state is `release`.
The shop excludes event items, which have an image in the `items/seasonal` asset directory.
Players receive these items free, but the assets give them a tier and a price.
With event items in the shop, the owned item cost and the item adoption of an event match are wrong.
A run records its heroes and shop items at capture, so `--resume` keeps them. Use a new `--run-id` to apply a changed rule.
The shop must contain 1 to 1,024 items with unique positive IDs and positive integer prices.
The total cost must fit in an unsigned 32-bit integer.
A valid match contains two teams of six players each.
The match result must agree with each player outcome. All winners must belong to one team.
The analysis reports the rejected match count.
The enemy inventory includes all six players before the analysis excludes calibration players from the model.

For each player, the analysis records the game state at five fixed times. These times are 9, 15, 20, 25, and 30 minutes.
The snapshots at these times are exact, so the analysis does not interpolate.
Each state contains these values:

1. The items that the player owns at that time. An item that the player sold before that time is not owned.
2. The player's net worth and the total shop cost of owned items.
3. The team lead: own team net worth minus enemy team net worth, divided by their sum.
4. The average match rank.
5. The match result.

The analysis divides matches by start time.
The last 20% of matches is the test fold.

## Item effects

For each assembly phase, a logistic regression predicts the match result from the state.
The model controls for relative net worth, total owned item cost, team lead, and rank.
It estimates an ownership effect and a net worth interaction for each item.
It includes the 32 most frequent item pairs with at least 100 observations at the phase.
Slot investment bonuses and hero level thresholds come from the recorded game assets.
Items with a supported imbue target use observed upgrade times for that ability.
Ability selection and upgrade timing use the same checks on match, win and loss counts.
The split-sample experiment derives imbues separately for each half. It excludes API timing data that combines both halves.
The model also measures how high-tier ownership varies with hero level. Ability inputs for fitting end at the development cutoff.

An effect compares players who own the item with players at the same time, wealth, team lead, and rank who spent the same souls on other items.
A positive effect means that the item wins more than the typical other use of those souls.

Regression fits share a 512 MiB budget for dense matrices.
A fit waits for memory when other fits hold the required capacity.
A single fit that exceeds the limit stops the run.

The analysis fits two levels of models:

1. A global model uses a separate baseline for each hero. Its item coefficients have a ridge penalty of 200.
2. A hero model uses one hero. Its ridge penalty of 300 pulls each item coefficient toward the global value.

Thus, a hero with few matches inherits the global estimate, and a hero with many matches uses its own data.
This is a simple form of hierarchical shrinkage.

Held-out log loss selected these penalties on three patches. The earlier penalties of 5 and 100 left rare items with large, unreliable effects.
After net worth, team lead, and rank, item ownership adds little information about the match result.
See [Research log](research-log.md) entries E1 and E2.

## Build assembly

The build grows in three phases: lane at 9 minutes, mid game at 20 minutes, and late game at 30 minutes.
Each phase starts with the previous inventory.
The selector scores each legal purchase at the median net worth for that hero and phase.
The total cost must fit the observed median item budget.
The inventory permits nine items in lane and twelve later. It permits four active items.
An upgrade consumes its owned components. The selector excludes all components of an owned upgrade.

The item score is:

`ln(adoption / 0.03) + effect / 0.025`

Adoption is the share of hero players who own the item at that phase.
The first term keeps the build close to items that players at this rank use.
An item needs an adoption of 3% before the first term becomes positive. It also needs this adoption to enter CORE at all, whatever its effect (E30).
The effect term accounts for consumed components and changes in investment bonuses, item interactions, and ability timing.
Paired held-out tests selected the effect scale 0.05 over 0.1 (E14) and then 0.025 over 0.05 after the adoption floor (E32). See [Research log](research-log.md).

The selector tries each CORE candidate in selection order. It can insert a purchase before items from earlier selection phases.
It first tries the position given by the upper end of the purchase window. Earlier deadlines have priority.
It checks the full sequence at each possible position until one fits. It omits a candidate when no position fits.
Each purchase must fit the available slots and its measured window. An owned component reduces the price of its upgrade once.
Purchases with missing timing follow measured purchases when the constraints permit.

Each target uses the observed median when the sequence permits it.
The target must cover all CORE spending so far and stay within the purchase window.
Targets cannot decrease or exceed the upper end of a later window.
An item without a measured window has no target.
The player buys MAIN CORE from left to right at the indicated net worth.

TIER 1 to TIER 4 list situational items: items outside MAIN CORE with an effect above 0.02 and an adoption of at least 1.5% at their most common phase.
Each tier shows at most six items.

The main build selects its key item from Tier 3 or Tier 4 CORE items.
The selection combines effect with the hero's adoption divided by adoption across all heroes.
The power spike uses the planned purchase target for the key item.
The ability order identifies the first ability upgraded to the maximum.
The inferred ability focus can differ from that ability.

## Additional builds

Each hero keeps its main build. The selector can add up to two builds from distinct observed item combinations.
This limit controls the number of installed entries. It does not establish the number of viable strategies for a hero.
The selector uses development matches and excludes the test fold.

A candidate key item must be Tier 3 or Tier 4 and have a positive hero effect.
Its hero adoption must be 5% to 70% at 20 or 30 minutes.
The item must have at least 100 distinct player matches with ownership at either time.
Repeated landmark snapshots do not increase this owner count.

The candidate uses those players' earlier and later item states.
At each phase, the selector recalculates item adoption, owner win rates, and median item spend for those players.
It retains the hero effect estimates and the existing assembly score.
Each phase needs at least 100 owner states. The candidate must include its key item in CORE.
Purchase net worth windows and imbue selections still use the complete hero cohort for each item.

The selector compares Tier 3 and Tier 4 CORE items to reject similar builds.
Each build must have at least one item that the other build does not contain.
Different items must account for at least 30% of the combined unique item cost.
The options `--variant-distinct-items` and `--variant-separation` change these two values. The catalog records them in `rules`.
On run `20261108T013049Z`, no candidate had a separation between 0 and 0.30, so the item count decided every rejection.
With one distinct item, 31 heroes had an additional build instead of 12. `explain_variant_candidates` reports the gate of each candidate.
Until E40, the default was two distinct items. With one item, the additional builds added a positive signal beyond the main build on two runs (z = 3.1 and 8.4), more than with two items (E40).
The two runs are one patch. E37 required a second patch, and the owner asked for more build varieties. The next patch must repeat E40.
Selection maximizes that cost difference multiplied by the square root of the distinct owner count.
The selector repeats this comparison against the main build and each selected additional build.

The selector fixes the candidate list from development matches.
The model evaluates and pools all selected candidates before the production fit.
Production uses all folds to rebuild these candidates and checks both separation rules again.
A cost threshold of zero leaves the item count requirement in effect.
The analysis keeps the evaluation with its hero ID and key item ID. It adds no replacement candidates.
Ability requests start at the later of the cohort start and patch start.
Development requests end at the development cutoff. Other requests end at the cohort cutoff.
Variant requests require the key item.
The analysis checks ability ownership against signature and ultimate assets for the selected client version.
The installer checks these assets again.
Insufficient ability evidence leaves the order unset.

## Community builds

The analysis compares the purchases from public builds with the generated builds of each hero.
The candidates use the same match dates, rank range, modes, and calibration filter as the generated builds.
Only the development matches can change a candidate. The test matches decide the comparison.

The [public index](https://deadlock-api.com/analytics/builds) identifies the published builds.
The API returns the hero and build identifiers for complete development hours, in windows of up to 31 days.
The analysis counts matches and wins from the local match data. It ignores the public win rates.

A processed replay records the first build that a player selected. A player can change the build during a match.
When equal revisions of a player row have different build identifiers, the analysis uses none of them.

The analysis does these steps for each hero:

1. Group the development matches by public build.
2. Keep a group with at least 100 matches, 20 different players, and a win rate above the hero average.
3. Calculate item adoption and median spending from the actual purchases of the group, including lost matches.
4. Require at least 100 observations at each of 9, 20, and 30 minutes.
5. Assemble CORE from the hero effects and the normal purchase rules.
6. Remove a candidate that is too similar to the development main build.
7. Compare each candidate with the main build on the test matches, as for an additional build.

For `n` candidates, the required contrast z is `sqrt(4 + 2 × ln(n))`. The value is 2 for one candidate.
It increases the necessary evidence when the analysis tests several candidates of one hero.
When a generated alternative already leads, the candidate must have a larger z against the main build.
It must also reach the required z directly against that alternative.

The candidate with the largest z wins. The lower public identifier wins a tie.
The purchases of the winner stay as tested, and the winner must be distinct from the final main build.
The hero keeps the winner and at most one other distinct additional build.
The variant identifier is `community-BUILD_ID`. The confidence label uses the test of this build alone.
Its test does not change the pooled estimates of the generated builds.

The run records the result of the public lookup in `raw/development-ability-inputs.json`.
A completed run keeps a failed lookup. Then no hero has a candidate.
The file `raw/community-comparison.json` records the counts, the purchase orders, the contrasts, and the decision for each candidate.
It has no player or match identifiers.

## Test against the main build

The held-out test of a build measures the build alone. It cannot tell which build of a hero is better.
Thus, each additional build also gets a contrast test against the main build of its hero, on the same test states.

At each test state, the items of the two latest phase sets are shared, main-only, or variant-only.
The model uses the owned cost share of each part, with the covariates and the landmark terms of the build test.
The contrast is the log-odds change when the player owns the variant-only items instead of the main-only items.
The standard error treats each match as one cluster.
A comparison requires at least 200 states and 20 distinct matches on each side.
The sign of the mean ownership difference assigns each match to one side. Ties count for neither side.
The contrast must vary independently of the other model inputs before regularization.
The analysis centers the columns within each group and normalizes them before it checks independence.
The catalog limits contrast observations to the available evaluation states in both builds.
The coefficient and standard error must be finite. The standard error must be positive.

When a comparison fails these checks, the guide shows `Comparison unavailable`.
The variant remains eligible for installation. Its comparison cannot select or remove a build.
An agreement estimate without independent variation has `limited` confidence.

| Contrast z | Result |
| --- | --- |
| −2 or less | The build tests worse than the main build. Production removes it. |
| −2 to 2 | No clear difference. The build stays. |
| 2 or more | The build tests better than the main build. |

The recommended build of a hero with several builds is the additional build with the largest contrast z of 2 or more. Without such a build, the main build is the recommended build. The only build of a hero is also recommended.
Its Steam title starts with a star `★`. The description of each additional build states the contrast in the line `WIN RATE VS MAIN BUILD`, in percentage points and z. Catalogs without observed win rates use the mark `BEST` and have no mark for an only build.
A removed build does not get a replacement, because a replacement would need more candidates tested on the test fold.
The confidence labels pool all tested additional builds before the removal, so the removal does not raise the pooled estimate of the other builds.
On a short run, almost every star marks the default main build. Few contrasts reach z = 2 there, and about as many as a placebo gives (E39, 6 days).

A placebo moved the contrast values between test states. Its z values had a standard deviation of 0.97 to 1.02 on three runs, so about 2.3% of builds without a real difference are removed.
The contrasts replicated between match halves on 18 days (correlation 0.41) and 12 days (0.33), but not on 6 days (0.08). A short run has large standard errors, so the gate removes few builds and marks few builds as better.
See [Research log](research-log.md), entries E39 and E41.

## Observed CORE win rate

The title of each build shows the win rate of the test matches in which a player bought a similar CORE.
A test match counts when the player owns at least 50% of the planned CORE cost at 20 minutes.
Each match counts once for a build. The same match can count for several builds.
The description gives the wins and the matches. A build without such a match shows `WR N/A`.

The rate is not adjusted for net worth or for the length of the match. Do not read it as the effect of the build.
The players did not necessarily follow the guide.
The recommendation uses the contrast with the main build, not this rate.
Thus, the recommended build can have a lower observed rate than another build.

## Counter panels

Each build can show three panels between MAIN CORE and TIER 1, from the mid game:

1. **VS WEAPON**: defensive items for an enemy team that deals mostly weapon damage.
2. **VS SPIRIT**: defensive items for an enemy team that deals mostly spirit damage.
3. **VS SUSTAIN**: anti-heal items for an enemy team that buys healing and lifesteal items.

The spirit share of a hero is the share of its first item purchases, by cost, in the spirit slot.
The enemy spirit share is the mean spirit share of the enemy heroes. A low enemy spirit share means more weapon damage.
The enemy sustain is the share of enemy item cost in healing and lifesteal items at the landmark. A share describes the enemy build without its wealth.
Players can see these enemy items in the game.

Fixed item groups define the panels:

1. Weapon defense: Battle Vest, Weapon Shielding, Bullet Resilience, Metal Skin, Plated Armor, and Return Fire.
2. Spirit defense: Spirit Shielding and Spirit Resilience.
3. Anti-heal: Healbane, Toxic Bullets, Decay, Crippling Headshot, Inhibitor, and Spirit Burn.

The sustain condition uses Bullet Lifesteal, Spirit Lifesteal, Leech, Siphon Bullets, Healing Rite, Healing Booster, Restorative Locket, Healing Nova, Healing Tempo, Rescue Beam, Melee Lifesteal, Lifestrike, Vampiric Burst, and Extra Regen.
The analysis finds the items by their class names. Items that a patch removes leave their group.
Item asset properties cannot select the defensive groups. One flag marks both own armor and debuffs on enemies.

Each run tests all groups at 20 and 30 minutes with all of its matches, in one global logistic model for each phase.
The model has a main term for the standardized enemy spirit share and a main term for the standardized enemy sustain.
The model also has hero terms, so the group terms compare players of the same hero (E31 in the research log).
For each group and each condition, it adds the number of owned group items multiplied by the condition.
The weapon and spirit groups use the spirit share terms. The anti-heal group uses the sustain terms.
The standard errors treat each match as one independent cluster.
A panel appears unless the run contradicts its group: a z value below −2 at a phase removes the panel.
Four patches confirmed the effects, so a short run with weak evidence keeps the panel.

A panel holds at most four group items outside MAIN CORE. Each item needs a hero adoption of at least 1% at 20 or 30 minutes.
The panel orders the items by adoption. The panel description is only "From midgame", because a longer text covers the items of a narrow panel.
The Markdown file states the z value of the run test at each phase.

See [Research log](research-log.md), entries E6, E7, and E9.
For defensive items, the difference between the 10th and 90th percentiles of enemy teams is about 0.05 log-odds for each item.
The anti-heal effect is about one third of this size.
The tests did not confirm a counter effect at 9 minutes.
The data is observational. Players can buy these items because of the enemy team, so the tests cannot prove that an item causes a win.

## Enemy heroes

The builds do not change with the enemy heroes.
E38 tested whether melee items win less against Vindicta, Grey Talon, Lash, and Celeste. They did not, also for Viscous alone.
A screen of each enemy hero alone found no enemy hero against which melee items win less or more.
The same screen found that anti-heal items win more against some heroes that heal themselves, such as Victor and Yamato. This result needs a test with a stated prediction. See [Research log](research-log.md), entry E38.

## Displayed item rates

Displayed item rates use all selected ranked player matches for that hero, including all source folds.
The query excludes calibration matches and applies the selected rank range.
Each player's first purchase of an item counts once per match. Later purchases of the same item do not count again.
Item win rate is buyer wins divided by buyer matches.
Pick rate is buyer matches divided by all eligible matches for that hero, including players who never bought the item.
Both rates show their numerator and denominator.

These counts include purchases at any time. They do not require ownership at a landmark or ownership of a variant's key item.
The same hero and item have identical display rates across all variants and phases.
Phase adoption and phase owner win rates remain assembly data. The presentation never substitutes them for missing purchase counts.
Wins cannot exceed buyers, and buyers cannot exceed hero matches. Only generic builds permit zero buyers.
It also rejects inconsistent counts across builds for the same hero and item.

These are observed item purchase statistics, not the complete build's win rate.
Purchase timing and the game state can affect which players buy an item. The rates do not prove that an item causes wins.

## Item imbue selection

MAIN CORE and situational items can include a native imbue target.
The analysis counts recorded targets on each player's first purchase of an item.
It uses the selected rank range and all source folds, and excludes calibration matches and empty targets.
The target needs at least 20 observations and more than half of the recorded targets for that hero and item.
Ties and weaker evidence leave the selection empty.

The current item asset must declare a recognized imbue type.
The target must belong to the hero and appear in the selected ability order.
Items that exclude ultimate abilities cannot select an ultimate ability.
These checks use current assets and observed selections. They do not model every ability compatibility rule.
The catalog stores the target identifier, its observation count, and the total recorded target count.
Steam receives the target through its native item field.
The build confidence label does not evaluate the imbue choice.

## Ability focus and titles

The focus selector uses supported imbue targets from MAIN CORE.
Current asset properties must identify a direct ability improvement, such as extra charges, spirit power, range, duration, damage, or reduced cooldown.
Items with reload effects or weapon damage triggers do not count as focus evidence.
Missing or unrecognized properties do not count. Situational items do not count.

All qualifying CORE targets must name the same ability.
That ability must belong to the hero and appear in the selected ability order.
The key item must support it, at least two CORE items must support it, or the first fully upgraded ability must match it.
Conflicting targets leave the focus unset. Ability upgrade order alone does not establish a focus.

The catalog stores the focus identifier, name, and supporting CORE item identifiers.
The title uses `ability + key item` when a focus exists.
Without a focus, the title names the first fully upgraded ability from the selected complete ability order.
This title fallback does not establish an inferred focus.
The title uses only the key item when no supported ability name is available.
The first icon shows the focus when available. Otherwise, it shows the first fully upgraded ability when the ability order exists.
The Steam description names the key ability and key item even when the title exceeds its limit.
It gives the planned net worth for the key item when a purchase window is available.
Without a complete order, the description can use the most frequently observed first fully upgraded ability.
Without that evidence, production uses the hero’s first signature ability as the default. It leaves the upgrade order empty.
The focus is an inference from observed choices and item properties. The build confidence label does not evaluate this inference.

Steam titles add the player name with `player name | title` and never add the hero name.
The title uses only the key item if the ability and item exceed 50 characters.
The formatter omits the player name if the complete title exceeds that limit.

## Evaluation

The analysis assembles each evaluated build from matches outside the test fold.
Those matches also supply its purchase windows. Installed builds use all selected matches.
At each phase, the test follows the planned order up to the phase budget, net worth, and slot limits.
In the test fold, agreement is the cost share of the build's phase set that the player owns.
A logistic regression predicts the match result from agreement, relative net worth, owned item cost, team lead, rank, and landmark.
The agreement coefficient is the change in log-odds from no agreement to full agreement.

| Confidence | Rule |
| --- | --- |
| `strong` | The coefficient minus two standard errors is above zero. |
| `moderate` | The coefficient is above zero. |
| `limited` | The coefficient is zero or less, or the test has fewer than 200 observations. |

The test of one build is noisy. In split-half tests, the coefficients of different heroes did not correlate on the large runs.
The standard error treats each match as one cluster, because the landmarks of one player share one result.
Main builds and additional builds have separate pools.
The pooled mean weights each estimate by the inverse of the sum of its sampling variance and the estimated variance between builds.
Shared match identifiers account for correlated estimates in the variance calculation.
The size of the move depends on the variance between builds beyond their noise. A build keeps more of its own result when that variance is large or its own error is small.
The catalog keeps the result of the build alone, and the Markdown file shows both values. See [Research log](research-log.md), entry E17.

The model compares full agreement with no agreement at equal net worth, team lead and rank.
The guide uses a 50% baseline to convert the coefficient `b` to a difference in percentage points.
The conversion is `50 × tanh(b / 2)`. It ranges from −50 to +50 points.
The model uses the same conversion for a variant comparison.
The estimate describes an association. It cannot establish causation.
The guide identifies an unavailable estimate separately from a fitted zero.

The installed build uses all folds.

## Comparison with simpler choices

A prototype compared item choice by effect only, by adoption only, and by the score above.
The test used the patch of 2026-10-09 with data to 2026-10-11, Ritualist I to Eternus V, and 41 heroes.
The pooled agreement coefficient was 0.168 ± 0.028 for adoption only and 0.191 ± 0.028 for the score above.
The difference is small and within the uncertainty of two days of data.
This comparison does not establish that the score gives every hero a better build than item popularity alone.

The research runner repeats the comparison for an extracted run.

```bash
blood run --release deadlock.research.main -- compare_item_scoring RUN_DIRECTORY [EFFECT_SCALE ...]
```

It estimates item effects once from development matches.
Each effect scale then assembles every hero's build, and one pooled model tests all builds on the test fold.
The effect scale `inf` selects by adoption only. The output is tab-separated text.

The run of 2026-10-12 used the patch of 2026-10-09, Ritualist I to Eternus V, 41 heroes, and 246,495 test states.

| Effect scale | Agreement coefficient | Strong | Moderate | Limited |
| --- | --- | --- | --- | --- |
| `inf` (adoption only) | 0.078 ± 0.021 | 12 | 15 | 14 |
| 0.4 | 0.115 ± 0.020 | 12 | 13 | 16 |
| 0.2 | 0.098 ± 0.020 | 10 | 18 | 13 |
| 0.1 (installed) | 0.089 ± 0.020 | 9 | 21 | 11 |
| 0.05 | 0.100 ± 0.020 | 9 | 20 | 12 |
| 0.025 | 0.281 ± 0.021 | 9 | 28 | 4 |

The scales from `inf` to 0.05 are within the uncertainty of each other.
The scale 0.025 gives a much larger coefficient. This result does not alone justify a change of the installed scale.
The test and the item effects use the same adjustment for net worth, team lead, and rank.
Thus, an item that players buy because they win can increase both values. The test can repeat the bias of the effect estimate.
A test that does not share this bias is necessary before a change of the installed scale.
This table uses the earlier ridge penalties of 5 and 100 and the earlier effect scale 0.1. See [Research log](research-log.md) for the results with the current values.

## Limits

The data is observational. Effects describe outcomes in similar observed states.
They do not prove that an item causes a win.
Players buy some items because of the game state, for example defensive items against a strong enemy.
The covariates do not capture all of the game state.
Net worth at the landmark is also partly a result of earlier items.
Variant owners must survive long enough and acquire enough souls to own the key item.
Their item combinations can reflect match conditions as well as different strategies.
The selection thresholds are engineering rules. They do not prove an optimal number of builds.
The star compares the builds of one hero on held-out matches. A build without a clear difference can be as good as the recommended build.
A held-out test with hero and landmark indicators found that variant agreement adds a small positive signal beyond main build agreement on seven runs.
The signal is weak on each run. See [Research log](research-log.md), entries E11 and E30.

## Research samples

Training fraction and stability comparisons order complete matches by start time and then by match ID.
Each sample determines its purchase medians, imbue counts, item pairs, and progression inputs.
The API cannot separate upgrade times by sample.
Both sides omit these times and use the recorded hero assets for level and investment thresholds.
The experiment reports this omission on standard error.
