# Milestone 1j: performance

The game must run smoothly on modest hardware. Its speed is measured and checked for every release, so it cannot quietly get slower.

## Why

On a Ryzen 9 8940HX with an RTX 5070, a game on the converted DE data dropped from about 23 fps to 3 fps within a minute.

A trace showed where the time went:
- The game redid its sprite work for every unit and tree on the map, every frame.
- It re-inserted components every frame, which made Bevy re-check its entity hierarchy thousands of times.
- It rewrote sprites even when nothing had changed.

The original game ran on 1999 hardware, so there is no reason for this one not to be far smoother.

## Targets

- **Reference low-spec machine:**
  - Intel Core i5-8250U (4 cores, 8 threads, 2017);
  - built-in Intel UHD 620 graphics;
  - 8 GB of memory;
  - Vulkan, DirectX 12 or Metal.

  The user chose this machine.
- **On that machine, in the heaviest realistic game,** the game runs at **60 fps or more**, with no frame under 50 fps.
  - The heaviest realistic game: 8 players with 200 population each, plus about 2,000 trees and resources, at 1080p.
- **On mid-range hardware:** 144 fps or more.
- **Frame budget on the reference machine (16.6 ms):**
  - simulation ≤ 4 ms per frame on average (one tick ≤ 10 ms at 20 ticks a second);
  - CPU-side drawing ≤ 5 ms;
  - GPU ≤ 8 ms.

## Work, in order

1. **Quick fixes:**
   - Animate only sprites that are on screen (with a margin) and not hidden by fog.
   - Change visibility in place instead of re-inserting components.
   - Write sprites and transforms only when they change.
   - Optimise dependencies in debug builds, so `cargo run` is usable.
2. **Benchmarks and gates:**
   - A headless simulation benchmark on scripted heavy scenarios, reporting ms per tick.
   - A `--bench` mode that plays a scripted late game with a moving camera and writes frame-time statistics (average, p99, lowest 1%).
   - CI runs the simulation benchmark and fails when it gets slower than the stored budget. GitHub's machines have no GPU, so the GPU side is measured on the reference machine before each release.
3. **Batched unit rendering:**
   - Units are drawn from instance buffers built straight from the game state, one draw per sprite sheet.
   - This replaces one entity per sprite part.
4. **Smaller textures:**
   - Sprite sheets are palette-indexed, with the player colour applied in the shader.
   - The renderer no longer keeps a copy of each sheet per player colour.
5. **Simulation at full population:**
   - spatial lookups for targets and collisions;
   - cheaper fog updates;
   - a sensible cost for moving groups.
6. **A low graphics setting** for weak machines.

## Rulings

- Off-screen units are not animated, so their animation sounds (attacks, deaths) are not heard. That is how the original behaves at the screen edge. It matters little, because the sound throttle already drops most of a battle's sounds.

## Measuring the frame rate

Findings from the first runs of `--bench`, on a Ryzen 9 8940HX with its Radeon 610M integrated GPU, forced with `WGPU_POWER_PREF=low` and limited to 8 cores with `taskset -c 0-7` as a stand-in for the reference machine:

- **Frame figures on a GPU vary a lot from run to run.** Three identical runs zoomed out gave 60, 141 and 100 fps on average. The cause is probably the integrated GPU's clock and power state. One run is not a result.
- **The release check therefore takes the median of five runs** at zoom 1 and zoom 3 (`OAR_BENCH_ZOOM`), and records all five in the release notes. A single bad run is not a failure; a median under the target is.
- **The simulation benchmark is the stable gate in CI**, because it has no GPU in it. It stays the only automatic gate.
- **Stand-in is not the reference.** The 610M and 8 cores are faster than an i5-8250U with UHD 620. The real reference machine still has to be measured before the milestone is called done.

### Runs held back by the display

A visible, focused window can be synced to the display's refresh rate by the compositor even when the game asks for no vsync. Such a run reports exactly 60 fps (59.999 to 60.27 were seen on both the RTX 5070 and the integrated GPU) and says nothing about the game. `--bench` therefore writes `display_capped: true` when the average sits within 0.5% of a common refresh rate (30, 60, 75, 90, 120, 144, 165). **The release check discards capped runs and repeats them**, with the window out of focus, until it has five uncapped ones.

### Memory

Peak resident memory of the eight-player benchmark is 1.2 GB with sprites loaded as they come into view, well inside an 8 GB machine. Video memory has not been measured yet: sheets are kept once per player, which palette-indexed textures would end.
