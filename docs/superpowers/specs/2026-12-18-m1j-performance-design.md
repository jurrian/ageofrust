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
