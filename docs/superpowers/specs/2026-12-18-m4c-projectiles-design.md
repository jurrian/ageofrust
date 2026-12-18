# Milestone 4c, part 1: projectiles and accuracy

Status: design, waiting for the user's approval.

## Intent

Ranged attackers (archers, the hunting villager, later buildings) shoot real arrows: an arrow leaves
at the moment DE's data says, flies for as long as its speed needs, and hits only if the target is
still where the arrow lands. Accuracy decides whether the arrow is aimed true. A moving target can
dodge. This replaces the cosmetic arrow of 0.10.0 with what the simulation does.

The user chose, in this order: cosmetic arrow first (done), then 4c; and two releases for 4c:
projectiles and accuracy first (this document), fractional hit points second (its own design, a
later save format).

## DE's data for it (read from `AoE2DE.dat`)

| | Archer | Crossbowman | Hunting villager |
|---|---|---|---|
| range | 4 | 5 | 3 |
| reload | 2 s | 2 s | 2 s |
| accuracy | 80 | 85 | 100 |
| dispersion | 0.33 | 0.33 | 0 |
| `frame_delay` | 15 | 15 | 10 |
| projectile speed | 7 tiles/s | 7 | 7 |
| projectile arc | -0.06 | -0.06 | -0.06 |
| `smart_mode` | 0 | 0 | 0 |

- `frame_delay` counts frames of the attack animation until the arrow leaves; its length is
  `frame_delay` times the time of one frame of the attack graphic. Melee units have `frame_delay`
  0 and keep landing at the start of the swing.
- Accuracy is a percentage. Dispersion is a distance in tiles.
- `smart_mode` 0: the arrow flies to where the target stood at launch; it does not lead it.

## Goals

- Real projectiles in the simulation: deterministic, in the checksum, saved and loaded.
- Launch after the data's delay, flight time from the data's speed, impact by position.
- Accuracy and dispersion from the data, rolled with the simulation's random numbers.
- The game draws the simulation's arrow and drops the cosmetic one.
- Old behaviour stays where the data has no projectile: an attack without one hits at once, as now.
  The sandbox data and the golden replays are unchanged.

## Non-goals (not in this part; in `docs/TODO.md`)

- Fractional hit points (part 2).
- Stray hits on other units an arrow passes or lands on, friendly fire, blast radius and splash,
  minimum range, leading a moving target, the arc's height as a physical effect, and buildings that
  shoot.
- Projectile sprites from the `.dat` (a thin line is drawn, as before).

## Rules (and what is unmeasured)

1. **Start of an attack:** as today, a unit in range with no cooldown attacks: the cooldown is set to
   the reload. With a projectile, the damage no longer lands now: a shot is scheduled for
   `launch` ticks later (`frame_delay` times the attack graphic's frame time, at most the swing).
2. **Launch:** if the shooter is gone, the shot is cancelled (stand-in: DE's behaviour is unmeasured).
   Otherwise the arrow starts at the shooter and is aimed at the target's position now. One random
   number decides accuracy: a roll below the accuracy aims true; otherwise the aim point is moved by a
   random offset inside a disc of the dispersion's radius (stand-in: DE's exact miss rule is not in
   the data; measure it on DE). The arrival tick is the distance divided by the speed, rounded up,
   at least 1.
3. **Arrival:** the arrow hits the target if it is alive and the aim point is within its reach: within
   the unit's radius of its centre, or inside a building's footprint (stand-in: DE's hit test is
   unmeasured; the radius is the collision radius from the data). A hit deals the attack's damage
   against the target's armour at that moment, by the same formula as now, and an animal still alive
   reacts as to any hit. An arrow that does not hit is gone. It also does not matter if the shooter
   died in flight.
4. A hunting villager's arrow behaves the same.

## Design

- **Data (`oar_data`):** `Attack` gets `accuracy: Fixed` (percent, default 100), `dispersion: Fixed`
  (tiles, default 0), `launch: Fixed` (seconds, default 0) and `projectile: Option<Projectile>` with
  `speed: Fixed` and `arc: Fixed`. All have serde defaults; they are in the data checksum only when
  a projectile exists, so older data hashes as before. `ranged` stays.
- **Converter:** reads accuracy, dispersion and `frame_delay` of the attacker and the speed and arc
  of its projectile unit (`projectile_id0`). `DATA_FORMAT` goes up.
- **Sim:** `Sim` holds `projectiles: Vec<Shot>` in launch order. A `Shot` has the shooter's id, the
  target's id, the player and attacker type (to find the attack and its upgrades at impact), whether
  it is the hunting attack, its state (waiting to launch at a tick, or in flight from a point to an
  aim point between two ticks). `Sim::projectiles()` gives read-only views for drawing. The shot
  step runs once per tick after units act. The checksum covers shots only when there are some.
- **Save:** `SAVE_FORMAT` 4. The new `ProjectileSave` list holds the shots; a frozen
  `save/v3.rs` migrates older saves (no shots), with a fixture of format 4 that holds a shot in flight.
- **Compatibility:** `PROTOCOL_VERSION` goes up (the simulation changed for converted data).
  `REPLAY_FORMAT` is unchanged: replays of the sandbox data play as before.
- **Game:** `arrows.rs` draws `Sim::projectiles()`: a thin line at its position between the two
  points, rotated along the flight, with the arc as a vertical offset. `Sim::shoots` goes.
- **Version:** a minor bump (the next real part of the milestone), not a major change: it adds to
  what a save holds with a migration, and breaks no save.

## Tests

- A shot launches after the delay and arrives after distance divided by speed.
- 100% accuracy hits a standing target every time; a target that walks away dodges; 0% accuracy
  with dispersion 0 still aims at the target (dispersion decides how far a miss goes).
- Over many seeds the share of hits against a standing target is within what accuracy and
  dispersion allow, and is deterministic for a seed.
- A cancelled shot (shooter dead before the launch) deals nothing; a shot in flight survives its
  shooter's death.
- A hit animal flees or fights back as after any hit; a hunter's arrow kills a deer in two hits.
- Save and restore with a shot waiting and a shot in flight gives the same checksum and the same
  future; a format-3 save loads (migration); the format-4 fixture round-trips byte for byte.
- On the converted DE data: the archer's accuracy, dispersion, launch delay and speed are the values
  above.
- The golden replays are unchanged.

## Approaches considered

- **Projectiles as simulation objects (chosen):** matches the data (speed, accuracy, delay), lets
  moving targets dodge, and is what the game draws. Costs a save format.
- **Instant hit with an accuracy roll:** no flight, no dodging, no state. Simple, but not DE: the
  data's speed, delay and the existing "ranged hits can be dodged" comment would mean nothing.
- **Projectiles as ordinary units:** reuses ids and drawing, but puts arrows through unit rules
  (selection, buckets, pathing, population) that do not apply. Rejected.
