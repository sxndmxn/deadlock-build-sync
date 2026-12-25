# How to read a build

## Panels

Each build has these parts:

1. **MAIN CORE**: the items to buy from left to right.
2. **VS WEAPON, VS SPIRIT, and VS SUSTAIN**: counter items from the mid game, for the main damage type of the enemy team and for enemy healing. Each run repeats the counter test and removes a panel when the run contradicts it.
3. **TIER 1 to TIER 4**: situational items for the matching shop tier. Buy one instead of a CORE item when the match makes it a better choice.
4. **Ability order**: the most common complete ability order at this rank.
5. **Description** gives a short purchase plan, the key ability, and the key item. It gives the power spike, measured win rate differences, confidence, and match data.

## Main and additional builds

A hero can have a main build and up to two additional builds. Each additional build is tested against the main build on held-out matches.
A build that tests worse than the main build is removed. A star marks the recommended build. For a hero with one build, it is that build.
For a hero with several builds, the recommended build is the additional build that tests best and clearly better than the main build. Without such a build, it is the main build.

## Community builds

The analysis also checks [community builds](https://deadlock-api.com/analytics/builds) for each hero.
It uses the purchases of the players who started with the public build, in the same ranked matches.
A candidate must beat the main build on held-out matches. It must also beat a generated alternative that already leads.
The generated builds stay when the evidence is weak or the public index is unavailable.
Open `raw/community-comparison.json` in the analysis directory to see each decision.
See [Community builds](build-method.md#community-builds).

## Title

Each title shows the observed win rate of similar CORE purchases, for example `★ 55.2% WR Flog + Sharpshooter`.
The star `★` marks the recommended build of each hero.
A test match counts when the player owns at least 50% of the planned CORE by cost at 20 minutes.
The description gives the wins and the matches. A build without such a match shows `WR N/A`.
The rate shows how those matches ended. It does not show that the build causes wins.

Build titles use `Steam name | ability + key item` when CORE items support a clear ability focus.
Otherwise, titles name the first fully upgraded ability from the selected ability order.
Titles use only the key item when no supported ability name is available.
A title that is too long with the win rate uses only the key item.
Titles omit hero names and stay within 50 characters.
The title states the inferred focus, and the ability panel states the upgrade order.

## Description

This historical Seven example used the earlier conversion from log odds. The sample contained 1,500 matches.

```text
Play around Power Surge with Toxic Bullets at about 19k net worth.
Ability order: max Power Surge first.
WIN RATE VS NO CORE: -5.2 pts at equal net worth
WIN RATE VS MAIN BUILD: -20.6 pts, z=-1.6
POWER SPIKE: Toxic Bullets at 19k
CONFIDENCE: limited, n=301
DATA: Ritualist I–Eternus V, 2026-11-05 to 2026-11-08
```

A main build has no `VS MAIN BUILD` line. Four lines after the stat lines identify the build to the installer.
`VS NO CORE` compares players who own all CORE items of the phase with players who own none, at equal net worth, in percentage points.
`VS MAIN BUILD` is the contrast with the main build. A z of 2 or more tests better, and a z of −2 or less removes the build.
Both values use a 50% baseline and the fitted log odds from the held-out test.
They estimate an association. They cannot establish causation or predict the actual win rate of players who follow the build.
The comparison requires 200 states, 20 distinct matches on each side, and independent variation after adjustment.
The CLI keeps variants with insufficient evidence and shows `Comparison unavailable`.
Catalogs before schema 13 lack these counts. Their comparisons cannot select the recommended build.
The Markdown file explains each number in full sentences.
On a short run, almost every star marks the default main build, because the test finds few clear differences.

## Item notes

Each item shows four lines:

```text
TARGET NET WORTH: 12000
ITEM WIN RATE: 52.3% (523/1000)
PICK RATE: 50.0% (1000/2000)
SOUL WINDOW: 8k-16k
```

Buy MAIN CORE items from left to right at their target net worth.
The target includes earlier CORE purchases and credits any owned upgrade components.
Optional items show the phase when the analysis selected them.
The item win rate is wins divided by buyer matches for this hero.
The pick rate is buyer matches divided by all selected matches for this hero.
Both rates show their numerator and denominator. Each player match counts once per item, regardless of purchase time or build variant.
These are observed item purchase statistics. They do not measure the complete build or prove an item causes wins.
Catalogs without purchase counts show `unavailable` until regeneration.
The soul window contains the middle half of the recorded net worth values at first purchase.

Items with sufficient match evidence also select an ability in the native **IMBUE ABILITY** control.
The target needs at least 20 first purchases and more than half of the recorded imbue selections for that hero and item.
Items without sufficient evidence leave the selection empty.

## Method and limits

The method estimates how much each item adds to the win probability in similar game states.
It then assembles a build from items that players at this rank use, tilted toward items that win more.
A test on held-out matches gives each build a confidence label: `strong`, `moderate`, or `limited`. The label pools the test with comparable builds of all heroes, because the test of one hero alone is mostly noise.
See [Build method](build-method.md) for the method, the test, and the limits.

The builds do not change with the enemy heroes. A test found that melee items do not win less against Vindicta, Grey Talon, Lash, and Celeste.

The data is observational. It does not prove that an item causes a win.
