# TODO

Things the user asked for that are not done yet. Remove an item when it is done.

- Hotfix while playing for fun: when I find a bug or problem, I want to fix it immediately, rebuild and hot load the new version. While that happens the game must pause with a message that the game is being fixed.
  - In multiplayer, the host pauses the game and propagates the new version. The clients fetch it from GitHub and build it themselves. The game continues when all clients are on the new version.

## Low priority: left over from milestone 1j (performance)

- Measure video memory of the eight-player benchmark. Only RAM is known (1.2 GB peak).
- Palette-indexed sprite textures, with the player colour in the shader. Sheets are kept once per player now, which costs video memory on a low-spec GPU. Converter and renderer change.
- Batched unit rendering: one draw per sprite sheet instead of one entity per sprite part. Only worth it if a real low-spec machine needs it: the CPU side is about 2.5 ms per frame on the fast machine.
- A low graphics setting for weak machines (lower render resolution, no smooth zoom).
- Measure on a real i5-8250U / UHD 620 laptop, the reference machine. The Radeon 610M with 8 cores is only a stand-in.
- Check that CI runs the simulation benchmark step on all three systems.

## Left over from versioning

- The lobby only compares `PROTOCOL_VERSION`. It should also refuse a player on a different game version (`major.minor.patch`), and show both versions in the error. Lockstep needs identical simulations, so a patch release can break compatibility too.
- Converted data has no format number: after a schema change old data fails with a parse error. Add one (written by the converter, checked on load) so the game can say "reconvert" for the right reason.
- Show the version in the start menu. `menu.rs` is being reworked in `m1k-de-interface`, so wait for that branch to merge.
