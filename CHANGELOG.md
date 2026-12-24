# Changelog

All notable changes to ageofrust, newest first. The version is `major.minor.patch`
(see "Versioning" in `CLAUDE.md`); a build number is added when the game is built.
Write entries under *Unreleased* as you work. The last step of a branch moves
them under a new version heading.

## [Unreleased]

## [1.0.0] - 2026-12-24

### Added

- Idle monks heal wounded friends nearby by themselves, as in The Age of Kings.

### Changed

- Version 1.0.0: the game plays by the rules of The Age of Kings with the art and sounds of your own copy. Saves made with 0.x versions load as before. Network play needs this version on both sides.

## [0.56.0] - 2026-12-24

### Added

- The computer player rings its town bell when something of its own near a Town Center is attacked, so its villagers go inside and add their arrows, and calls them out again afterwards.
- Mangonels and onagers throw a spray of stones with dust trails, as in The Age of Kings; only one stone does the damage, as before. Convert your game data again to see them.
- The game shows The Age of Kings' icon in the toolbar and dock, read from your own copy of the game.

### Fixed

- A computer player with no villagers, no soldiers and no way to make any now resigns, so the match ends instead of waiting for you to hunt down its last houses. This also ends such a match loaded from a save. Network play needs this version on both sides.

## [0.55.1] - 2026-12-24

### Fixed

- A new villager sent to a tree, mine, berry bush, farm or foundation by a gather point starts working on it, as in The Age of Kings, instead of only walking there. Network play needs this version on both sides.

## [0.55.0] - 2026-12-24

### Changed

- The computer player goes for the win: it attacks what Conquest asks to destroy instead of farms and sheep, keeps attacking while its own town is under attack, and on Hard and Hardest hunts villagers and production buildings and finishes off a beaten enemy at once. Attack waves are the size The Age of Kings' scripts ask for.

### Fixed

- The computer player's army no longer stands still for the rest of the game after being sent at something it cannot reach. Network play needs this version on both sides.

## [0.54.0] - 2026-12-24

### Fixed

- Archers, skirmishers and hand cannoneers can garrison in Town Centers, towers and castles and board transport ships, and add their arrows in a building. As in The Age of Kings, siege weapons go into none of them, cavalry only into castles, and monks go into all three.
- A Town Center that villagers build now holds units, shoots and has its bell, like the one you start with; ones in saved games too. Convert the game again; network play needs this version on both sides, and older replays no longer play.
- An empty Town Center shoots no arrows, and a full one at most 10, as in The Age of Kings. A Chu Ko Nu inside a building adds fewer arrows, as there.
- A decided match now stands still: once only one player is left (by conquest, resigning or a cheat), units, fighting, the computer players and timers stop. You can still look around the map, save and leave. A beaten player in a game with three or more players watches on until the others are done.
- Converting a building with units inside converts the building, not another unit.
- A player whose last units are converted by monks is now beaten at once, not only at the next death. Old replays no longer play, and network play needs this version on both sides.

## [0.53.0] - 2026-12-24

### Added

- A selected building shows The Age of Kings' waving flag at its gather point. Convert your game data again to get it.
- Gold can be sent as tribute too.

### Changed

- Setting a gather point on a tree, mine, building or animal puts it on that object itself, not on the spot of its picture you clicked.
- The Market's buttons are where The Age of Kings has them: "Sell:" wood, food and stone in the second row and "Buy:" the same in the third, with their icons and the price on each button, greyed out when you cannot pay. Tribute moved to the next page.
- Market prices are shared by all players and stay between 20 and 9999 gold a lot before the fee.
- Trade carts and cogs trade with another player's Market or Dock, no longer with your own, and are paid when they are back home. Network play needs this version on both sides, and replays with trade from before no longer play right.

### Fixed

- What lies in the fog of war is darkened like the ground around it: buildings, their foundations, trees, mines and rubble are no longer bright. Other players' buildings and resources look as you last saw them, without moving, until you see the spot again, even if they were destroyed meanwhile.
- A farm being built shows bare soil, plowed in stages as in The Age of Kings; the crops appear when it is finished.
- Right-clicking an unfinished farm with a villager builds it, instead of saying "cannot gather that".
- When several villagers finish a farm, one farms it and the others go on to the next farm nearby, instead of standing idle.

## [0.52.0] - 2026-12-24

### Changed

- Units that do not fight walk away when they are attacked. As in The Age of Kings, a working villager runs a few steps and goes back to its work, an idle one stays where it ran to, idle monks and transport ships move off, and a villager fights off a wild animal. Your orders to move, attack or go inside are kept. Unlike AoK, trading carts and fishing ships at work, and sheep struck by anyone but a gatherer, walk away too. Network play needs this version on both sides.
- When a lumberjack's tree runs out, they take the tree closest to where they drop off their wood (Lumber Camp or Town Center), so the walk home stays short. This differs from The Age of Kings, which takes the tree closest to the villager. Old replays no longer play, and network play needs this version on both sides.

### Fixed

- Forests are no longer all dead trees: as in The Age of Kings, each tree shows one of its kind's many looks, picked at random, and so do gold and stone mines and berry bushes. The game converts its sprites again after this update.

## [0.51.0] - 2026-12-24

### Changed

- Arrows fly as in The Age of Kings: from the archer's bow or high up on a tower, castle or Town Center, in an arc, tipping over as they come down, with a shadow on the ground. The extra arrows of a volley spread out, so some miss, and a shot that goes wide strays further the longer its flight. Convert the game again; network play needs this version on both sides, and older replays no longer play.

### Fixed

- Arrows no longer point the wrong way while they fly, and are no longer invisible when flying east.

## [0.50.3] - 2026-12-24

### Added

- F11 switches the game between a window and full screen.

## [0.50.2] - 2026-12-23

### Fixed

- Units take up square room, as in The Age of Kings: fighters no longer stand partly inside one another, a newcomer goes round to a free place beside the target, and more of them fit around it. Very large crowds on one unit still overlap. Old replays no longer play, and network play needs this version on both sides.

## [0.50.1] - 2026-12-23

### Fixed

- The view can no longer be scrolled off the map: as in The Age of Kings, its middle stays on the map.

## [0.50.0] - 2026-12-23

### Added

- Difficulty levels for the computer player, as in The Age of Kings: Easiest, Easy, Moderate (the default), Hard and Hardest, chosen on the start screen. They decide how often and from which age the computer attacks, how many soldiers answer an intruder, how far it grows and what it researches; Easiest and Easy wait for you before advancing, and Hardest is given resources as AoK's computer is. The level is saved with the game; older saves play at Moderate. Network play needs this version on both sides.

### Changed

- The computer player plays much better: it keeps training villagers and building houses, builds lumber and mining camps next to what it gathers, finishes abandoned foundations, advances through the ages, researches upgrades, trains what counters your army, attacks in waves and defends its town.

### Fixed

- The game no longer crashes when a farm or other building is laid over a dead farm.
- The game no longer crashes when a villager carrying a large load is sent to a job that carries less.

## [0.49.0] - 2026-12-23

### Added

- The Town Center has a town bell (B), as in The Age of Kings: villagers around it run into Town Centers, towers and Castles, the nearest first. Press it again, or use Back to work (W) on a building, and they come out and take up their work again. Convert the game again for the bell's pictures and sounds. Network play needs this version on both sides.

### Changed

- Saves use a new format that also keeps the bell and the villagers' remembered work; older saves still load.

## [0.48.2] - 2026-12-23

### Fixed

- Units attacking the same target move around it instead of staying stacked on top of each other.
- Archers and other ranged units shoot a target they cannot walk up to, such as one across water or behind trees, instead of giving up.
- Old replays no longer play, and network play needs this version on both sides.

## [0.48.1] - 2026-12-23

### Fixed

- Attack animations and swing sounds keep time with the hits, as in The Age of Kings: a shooter plays its attack once for each shot and then stands, and a melee attacker swings without pause, its blows landing at the middle of a swing. Melee hits so keep the reload time on average, but the gap between two can be a swing shorter or longer. The game converts its data again; saves from earlier versions load; old replays no longer play, and network play needs this version on both sides.

## [0.48.0] - 2026-12-23

### Added

- The map scrolls when the mouse is at an edge or corner of the window, also over the top and bottom panels, but not while a mouse button is held. During a match the pointer stays inside the window (not on macOS); open the game menu or switch windows to free it.

## [0.47.2] - 2026-12-23

### Fixed

- Sheep, boars, wolves and hawks are much quieter: as in The Age of Kings, their idle cries are only heard now and then (the sheep on about one in 25 of its idle movements), not on every one. The game converts its data again on this version.

## [0.47.1] - 2026-12-22

### Added

- Cheat codes `marco` (the whole map is shown as explored) and `polo` (the fog of war is lifted), after saying i am weak in a single-player game.

## [0.47.0] - 2026-12-22

### Added

- Press Enter to chat: the line is shown to everyone for a few seconds. Type i am weak to turn the cheat codes on (single-player only): rock on, lumberjack, cheese steak jimmy's, robin hood and coinage give 1000 of a resource, i r winner wins, black death destroys the other players, and resign gives up. Network play needs this version on both sides.

## [0.46.0] - 2026-12-22

### Added

- Catapult stones and other shots are drawn with their own sprites, in the shooter's colour, flying in the direction of the shot. Convert the game again.

## [0.45.8] - 2026-12-22

### Added

- Buildings that hold garrisoned units show The Age of Kings' little flag in the owner's colour, and a monastery that holds a relic shows the relic flag. A relic let out of a building can be picked up again. Convert the game again; network play needs this version on both sides.

## [0.45.7] - 2026-12-22

### Fixed

- The villager's two build menus no longer mix: walls, the gate and towers are in the military menu, and each menu lists its buildings in The Age of Kings' order. Convert the game again.

## [0.45.6] - 2026-12-22

### Fixed

- A Town Center you build is a drop-off point for resources like the first one, and villagers walk to the nearest drop-off, measured to the building's edge. Convert the game again; network play needs this version on both sides.

## [0.45.5] - 2026-12-22

### Added

- A farm that runs empty is renewed by itself when you have the wood for a new one; the farmer keeps working it. Network play needs this version on both sides.

## [0.45.4] - 2026-12-22

### Fixed

- A unit converted by a monk is no longer attacked by the converter's own forces: they stop and go idle. Network play needs this version on both sides.

## [0.45.3] - 2026-12-22

### Changed

- After finishing a building, villagers go on to build an unfinished building of yours close by (within 6 tiles) before looking for resources. Network play needs this version on both sides.

## [0.45.2] - 2026-12-22

### Changed

- A tree that is being chopped lies felled while it still holds wood, and units can walk across it to the next tree; when it is empty only its stump is left.

## [0.45.1] - 2026-12-22

### Fixed

- A farm can now be placed where units are standing, as in The Age of Kings; they simply walk on across it.

## [0.45.0] - 2026-12-22

### Changed

- The Age of Kings' game screen looks like the original's: the resource counters and population in a strip at the top left, the age's name at the top and the menu buttons at the top right, and one panel along the bottom with the command buttons on the dark part, the selection and the production queue on the parchment, and the minimap in its diamond. The panels are The Age of Kings' own pictures for the player's civilisation, in the size nearest to the window, and the map is seen above the bottom panel. Convert the game again to get them.
- **Compatibility:** the converted data format is 52; the game converts your data again at the next start.

## [0.44.2] - 2026-12-22

### Fixed

- Hotkeys no longer share keys with the camera: W, A, S and D are free for hotkeys, and the arrow keys pan (set `wasd_pan: true` in `settings.ron` to pan with the letters too). A key that the camera, a control group or the menu owns does nothing else, and its button no longer shows it. When two hotkeys share a key on one page, the game logs a warning naming both and keeps the first.

## [0.44.1] - 2026-12-22

### Fixed

- **Units keep their own spacing:** walking, working and fighting units no longer stack on one spot: villagers at one tree, builders at one foundation, units leaving a building or walking to the same point are pushed apart softly, without holding anyone up. Old replays and the lobby need this version (replay format 7, protocol 65).
- **Multiplayer:** the protocol number is 71 and the replay format 7, so this version cannot play against older ones or play back older replays.

## [0.44.0] - 2026-12-22

### Changed

- **The Age of Kings needs only The Age of Kings:** converting your copy (folder, CD or ISO) no longer asks for the Definitive Edition. Sprites, terrain, sounds, icons, cursors, text and the default keys all come from the Age of Kings files. Reconvert once (data format 49).
- **The first-run screen shows progress:** after you choose the folder or ISO, a progress bar and the current step (reading the data, sprites 123/485, sounds, interface) are shown while it converts, and the game starts by itself when it is done. A failure shows the reason and lets you choose again.
- **The Age of Kings interface:** unit, building and technology icons and the resource icons are the original's; the panels and buttons are drawn plainly until the original look is rebuilt.
- **Compatibility:** the converted data format is 51; the game converts your data again at the next start.

## [0.43.2] - 2026-12-22

### Fixed

- **Town Center arrows show:** the Town Center now shoots its arrows at enemies in range (in the Age of Kings rules it shot none, because its arrow was missing from the converted data); the arrows grow with the villagers inside, as before. Simulation and converted data changed: the lobby refuses older releases and the data is converted again.
- **Compatibility:** the converted data format is 50 and the protocol number 70, so this version cannot play against older ones; the game converts your data again at the next start.

## [0.43.1] - 2026-12-22

### Changed

- **Felled trees stay felled:** a chopped-down tree's trunk now lies on the ground for ever beside its stump, and the stump no longer vanishes after a while. This changes the game's data and its rules for other players, so the lobby wants this release on both sides; run `oar-convert` again for the new data folder.
- **Compatibility:** the converted data format is 49 and the protocol number 69, so this version cannot play against older ones; the game converts your data again at the next start.

## [0.43.0] - 2026-12-22

### Added

- The Delete key (and Backspace) deletes the selected units and buildings: they die at once, and a deleted building lets its garrison out. Online games need the same release (protocol 65).
- **Multiplayer:** the protocol number is 68, so this version cannot play against older ones.

## [0.42.3] - 2026-12-22

### Fixed

- **Gatherers carry on when their resource runs out:** a villager whose sheep, deer, tree, bush, mine, fish or farm is used up or has rotted away goes on to the nearest one of the same kind within its search radius (4 tiles) of where it worked, and picks up a half-full load there instead of delivering first. A shepherd or hunter whose carcass is gone kills the nearest live animal of the same kind. A full villager delivers first and returns to the new one; only with nothing near does it deliver and go idle.
- **Multiplayer:** the protocol number is 67, so this version cannot play against older ones.

## [0.42.2] - 2026-12-22

### Changed

- **Training at the population limit:** you can order a unit when there is no room; it is paid and queued, but does not start until population is available, and you are told what is needed (houses, or the limit of 200). This replaces the refusal of 0.37.1, and the train buttons are no longer greyed out for lack of room.
- **Multiplayer:** the protocol number is 66, so this version cannot play against older ones.

## [0.42.1] - 2026-12-22

### Added

- **Double click selects all of a kind:** double clicking one of your units or buildings selects all of your units of the same type that are on screen; hold Shift to add them to the selection.

## [0.42.0] - 2026-12-22

### Added

- **Cancel training and research:** click an icon in a building's queue to cancel it. The whole price comes back, the next item moves up and starts from zero, and a cancelled technology can be chosen again.
- **Multiplayer:** the protocol number is 65, so this version cannot play against older ones.

## [0.41.1] - 2026-12-22

### Fixed

- **Buildings see only once they are built:** a foundation no longer reveals the map around it; its line of sight switches on when construction finishes.

## [0.41.0] - 2026-12-22

### Added

- **First start asks for The Age of Kings:** when the game has no converted data and no copy of The Age of Kings is known, it shows a screen asking for your own copy (the installed folder, the CD's folder, or an ISO file of your disc), converts it and starts again. An ISO file also works with `--aok`, `OAR_AOK_PATH` and `oar-convert`, without mounting it. The README has a new section, "Getting The Age of Kings".

## [0.40.2] - 2026-12-22

### Fixed

- **Walls join up:** palisades, stone and fortified walls now show the piece that fits their neighbours (a straight run, or a post at corners, junctions and loose ends), and gates join walls too; they change as neighbours are built or destroyed.

## [0.40.1] - 2026-12-22

### Fixed

- **Fishing ships gather at each target's own rate:** as in The Age of Kings' data, a fishing ship takes 0.49 food a second from deep fish, 0.28 from shore fish and 0.21 from a fish trap (it took 0.49 from all of them). The villagers' rates and every resource amount were checked against the game's data and are right.
- **Compatibility:** the converted data format is 48 and the protocol number 64, so this version cannot play against older ones; the game converts your data again at the next start.

## [0.40.0] - 2026-12-22

### Added

- **Mouse cursors as in The Age of Kings:** the mouse shows what a right click would do: the sword over an enemy (or an animal) your fighters can attack, the hand over something your villagers can gather or hunt, the hammer over a building to build or repair, the stairs over a building your units can enter, and the pointer elsewhere, over the interface and while nothing is selected. AoK has no separate pick or axe cursors, so every resource shows the hand. Your data is converted again at the next start.

## [0.39.1] - 2026-12-22

### Fixed

- **New units no longer stand still at a blocked gather point:** a unit trained at a building whose gather point lies on a tree, a building or a wall now walks to the nearest tile it can reach, instead of staying where it appeared. Network protocol raised to 60.
- **Multiplayer:** the protocol number is 63, so this version cannot play against older ones.

## [0.39.0] - 2026-12-22

### Added

- **Builders go to work:** a villager who finishes a Lumber Camp, Mining Camp, Mill or Dock starts gathering the nearest tree, gold or stone, berries or fish.
- **Multiplayer:** the protocol number is 62, so this version cannot play against older ones.

## [0.38.0] - 2026-12-22

### Added

- **Walls are dragged out:** choose a palisade, stone or fortified wall, press where it starts, drag and let go where it ends: a line of wall segments is laid (only on free tiles, as many as you can pay for; the message line shows the count and cost), and your builders raise them one after the other. Right click or Esc cancels; Shift keeps placing. The message is also in the lobby's protocol: `PROTOCOL_VERSION` is 59.
- **Multiplayer:** the protocol number is 61, so this version cannot play against older ones.

## [0.37.2] - 2026-12-22

### Fixed

- **Every technology has its button:** a research building shows the technologies it researches as soon as their earlier technologies are done, as in The Age of Kings, and greys out the ones you cannot start yet, with the reason in the tooltip (the Feudal Age at the Town Center says "Requires 2 of: ..." buildings). Before, the Feudal, Castle and Imperial Age buttons only appeared once their buildings stood. The buttons follow the game's own order, and more than nine can show.
- **Compatibility:** the converted data format is 47; the game converts your data again at the next start.

## [0.37.1] - 2026-12-22

### Fixed

- **Training needs room:** a unit is only queued when the population has room for it, counting the units you already have and those waiting in training queues. Without room nothing is queued or paid, you get "You need more houses to continue unit production." (or "You have reached your population limit."), and the train button is greyed out.
- **Multiplayer:** the protocol number is 60, so this version cannot play against older ones.

## [0.37.0] - 2026-12-22

### Fixed

- **Farms work as in The Age of Kings:** only one villager works a farm; a second one sent to it stands idle. The farmer stands in the field, and units walk across farms. An exhausted farm becomes a dead farm, drawn as AoK's fallow field, which lasts three minutes; right-click it with a villager to rebuild the farm, or place any building over it.
- **Meat as in The Age of Kings:** the food in a carcass (sheep, deer, boar) rots away while it lies, gathered or not, at each animal's own rate (a sheep or deer loses 1 food every 4 seconds, a boar 2 every 5), and the carcass stays until its food is gone. A hunter carries up to 35 food a trip, a shepherd gathers sheep at 0.33 food a second and a villager fishing from the shore at 0.43, all from AoK's data.
- **Compatibility:** the converted data format is 46 and the protocol number 59, so this version cannot play against older ones; the game converts your data again at the next start.

## [0.36.0] - 2026-12-22

### Fixed

- **Unit upgrades take effect:** researching Man-at-Arms, Long Swordsman, Crossbowman, Guard Tower, Keep, Fortified Wall and every other unit upgrade of The Age of Kings turns your units of the old kind into the new one (on the map, inside buildings and in training queues), keeping their share of hit points. The train and build buttons show the new unit, with its own icon, name and cost.
- **Ages strengthen buildings:** each age gives your buildings the armour of their new look, and the barracks, archery range and stable its extra hit points, as in The Age of Kings; Fortified Wall does the same for gates.
- **Ballistics, Guard Tower and Keep work:** Ballistics makes archers, towers and ships aim ahead, and the Guard Tower and Keep make the arrows of a tower's garrison stronger.
- **Heavy Plow, Careening, Dry Dock:** farmers carry one more food; transport ships hold 5 and 10 more units; the Chinese town centre houses 10.
- **Technologies not done yet are labelled:** a technology the game does not carry out in full yet (Cartography, Spies/Treason) still can be researched, and its button says "not implemented yet".
- **Compatibility:** the converted data format is 45 and the protocol number 58, so this version cannot play against older ones; the game converts your data again at the next start.

## [0.35.1] - 2026-12-22

### Fixed

- **Multiplayer lobby:** while players wait in the lobby, the game is not shown, heard or simulated behind it; the lobby is a plain screen until the host starts the match.
- **Multiplayer start:** the lobby offers every converted Age of Kings map (Arabia first) and starts on one; a map that cannot start shows its reason in the lobby instead of ending the game.

## [0.35.0] - 2026-12-22

### Fixed

- **Every building trains its units:** a selected building now offers everything The Age of Kings lets it train for your civilisation, such as the Spearman at the Barracks, the siege weapons, the monks, the ships and the unique units at the Castle, in AoK's button order. A unit shows once the technology that enables it is researched, as in AoK.
- **The build menus have their icons:** the villager's Economic and Military building buttons, Back, Unload and the stance buttons show The Age of Kings' own button pictures.
- **A full population is made clear:** when a building has a unit ready but no room for it, the game says "You need more houses to continue unit production." (or "You have reached your population limit." at 200), and the population number in the top bar turns red while the message shows, as in The Age of Kings.

### Changed

- **Compatibility:** the converted data format is 44 (train button order), and the interface is converted again for the new icons; the game converts your data again at the next start.

## [0.34.2] - 2026-12-22

### Fixed

- **Units no longer stand on top of each other:** a group sent to one point spreads out around it, and idle units that overlap step apart, each keeping the room its size in The Age of Kings' data gives it. They are never pushed into buildings, trees or water. Walking units still pass through each other for now.
- **Multiplayer:** the protocol number is 57 and the replay format 6, so this version cannot play against older ones or play back older replays.

## [0.34.1] - 2026-12-22

### Fixed

- **Units face the way they walk:** The Age of Kings' sprites start at south, the game at east, so units walked sideways; the angles are now reordered when converting (sprite stage version 7: the game converts your sprites again at the next start).
- **Villagers use the right animations:** each job takes its working and carrying animations from The Age of Kings' own task data. Farmers get their own, repairers and builders hammer, and a gatherer without a working animation no longer shows the fighting one.
- **Felled trees:** the trunk now lies for a few seconds, left or right, before fading, with the stump beneath it.

## [0.34.0] - 2026-12-20

### Changed

- **The Age of Kings' own art:** with The Age of Kings' rules, units, buildings, trees, animals and terrain are now drawn with AoK's own sprites and tiles, read from your copy of AoK (installed, or straight from its CD), not with DE's. Sounds and the interface are still DE's for now.
- **Compatibility:** the converted data format is 43; the game converts your data again at the next start.

### Fixed

- **Farms are visible:** a farm is drawn as its field, as in The Age of Kings, and every building stands on its foundation.

## [0.33.0] - 2026-12-20

### Added

- **Conquest victory:** a player is beaten once they have no villagers, soldiers, warships or buildings left, as in The Age of Kings' Conquest game. Walls, gates, farms, fish traps, trade carts and cogs, transport and fishing ships, relics and sheep no longer keep a beaten player in the game.
- **Multiplayer:** the protocol number is 56, so this version cannot play against older ones.

## [0.32.1] - 2026-12-20

### Fixed

- **Sheep:** a villager told to take one of your own sheep now kills and eats it. Before, right-clicking your sheep did nothing, as The Age of Kings' maps give every player their own herd.
- **Right-clicking next to a building:** an animal or unit under the cursor now wins over the building behind it, so a click on a sheep beside the town centre no longer sends the villager into the town centre.
- **Multiplayer:** the protocol number is 55, so this version cannot play against older ones.

## [0.32.0] - 2026-12-20

### Added

- **The Age of Kings' own maps:** with The Age of Kings' rules the game now plays AoK's sixteen random maps, such as Arabia, Black Forest and Highland, read from your copy of AoK (installed, or straight from its CD). Before, it ran DE's newer scripts, which ask for animals AoK doesn't have, so maps came out with no sheep, deer or berries.

### Fixed

- **Forests had no trees** with The Age of Kings' rules: forests were painted on the ground with nothing to chop. They now grow their trees again.
- **Start villagers:** each player starts with their civilisation's villagers (3 in The Age of Kings), not the single one AoK's map scripts place.
- **Compatibility:** the converted data format is 42 and the network protocol 54. The game converts your data again at the next start, and players need the same release.

## [0.31.3] - 2026-12-20

### Fixed

- A damaged or hand-edited save with impossible training, building or carried amounts is refused with a message instead of crashing the game later.

## [0.31.2] - 2026-12-20

### Changed

- **Missed shots:** an arrow that is aimed off now hurts the first enemy unit in its way, at half strength, as in The Age of Kings. Tower and castle arrows do this always. Scorpion bolts pass through and hurt every enemy on their line, their target in full and the others at half. Read from the original game's projectile code.
- **Saves:** the save format is 15; a save holds which arrows in the air were aimed off. Older saves load as before.
- **Multiplayer:** the protocol number is 53, so this version cannot play against older ones.

## [0.31.1] - 2026-12-20

### Changed

- **Builders:** villagers who finish a Lumber Camp, Mill, Mining Camp or Town Centre now go idle, as in The Age of Kings; they no longer walk off to gather on their own. Builders of a farm still farm it. The rule is read from the original game's unit AI.
- **Multiplayer:** the protocol number is 52, so this version cannot play against older ones.

## [0.31.0] - 2026-12-20

### Added

- **Stances:** select soldiers and pick Aggressive, Defensive, Stand ground or No attack. Aggressive units seek and chase enemies; defensive ones chase a target they found themselves only up to 5 tiles from where they stood, then walk back; units standing ground do not chase at all; with No attack they do not look for enemies. Your own attack orders are always carried out. The rules are read from The Age of Kings' unit AI.

### Changed

- **Saves:** the save format is 14; a save holds each unit's stance. Older saves load as before.
- **Multiplayer:** the protocol number is 51, so this version cannot play against older ones.

## [0.30.0] - 2026-12-20

### Changed

- **Soldiers choose targets as in The Age of Kings:** an idle unit picks among the enemies in reach those that can fight back first, then weighs how near each is, how quickly it can kill it, and which kind of enemy has been hitting it over the last minute, and it keeps to its current target when it is as good. Before, it always took the nearest. The rules are read from the original game's unit AI.
- **Saves:** the save format is 13; a save holds each unit's memory of what hit it. Older saves load as before.
- **Multiplayer:** the protocol number is 50, so this version cannot play against older ones.
- **Converted data:** the data format is 41, so the data is converted again on the first start.

## [0.29.9] - 2026-12-19

### Changed

- **Volleys leave in a stream:** a castle's, tower's or Chu Ko Nu's arrows leave one or two at a time, a moment apart, as in The Age of Kings, instead of all at once.
- **Multiplayer:** the protocol number is 49, so this version cannot play against older ones.

## [0.29.8] - 2026-12-19

### Changed

- **Extra arrows hit with their own strength:** the Chu Ko Nu's extra bolts do 3 pierce damage, less than its first (8), and a tower's garrison arrows hit as the Keep's; the Castle's and the Longboat's extra arrows are as strong as the first, as in The Age of Kings' data.
- **Idle soldiers look around every 3 seconds:** an idle unit looks for an enemy once per its search time in the data, not every moment.
- **Saves:** the save format is 12; a save marks a volley's extra arrows still in the air. Older saves load as before.
- **Multiplayer:** the protocol number is 48, so this version cannot play against older ones.
- **Converted data:** the data format is 40, so the data is converted again on the first start.

## [0.29.7] - 2026-12-19

### Fixed

- **Villagers work before they fight:** when a villager could either fight what you click or work on it, it works, as in The Age of Kings: it hunts a deer rather than attacking it.

### Changed

- **Converted data:** the data format is 39, so the data is converted again on the first start.

## [0.29.6] - 2026-12-19

### Fixed

- **Fish stay in the water, again:** 0.26.2 missed the land the map script lays down first under the players' starting areas, where fish still appeared. Fish now only go where the map is water.

### Changed

- **Multiplayer:** the protocol number is 47, so this version cannot play against older ones.

## [0.29.5] - 2026-12-19

### Changed

- **Trebuchets pack up:** a trebuchet that has been shooting packs up for 11 seconds before it moves, as long as it takes to unpack, as in The Age of Kings.
- **Saves:** the save format is 11; a save holds whether a siege weapon is unpacked. Older saves load as before.
- **Multiplayer:** the protocol number is 46, so this version cannot play against older ones.

## [0.29.4] - 2026-12-19

### Added

- **Gather point on a building:** set a building's gather point on one of your buildings that holds the new units (a tower, a Town Centre, a ship), and they go inside when they are done.

### Changed

- **Multiplayer:** the protocol number is 45, so this version cannot play against older ones.

## [0.29.3] - 2026-12-19

### Added

- **Stray arrows and piercing bolts:** a tower's or castle's arrow that misses can hit another enemy where it lands, and a scorpion's bolt hurts every enemy on its line.

### Changed

- **Multiplayer:** the protocol number is 44, so this version cannot play against older ones.
- **Converted data:** the data format is 38, so the data is converted again on the first start.

## [0.29.2] - 2026-12-19

### Added

- **Garrisoned units add arrows:** a Castle shoots 5 arrows, a Town Centre and a tower 1, and each villager, archer, cavalry archer or hand cannoneer inside adds more, as many as its strength gives, up to 21, 11 and 5. The rules are read from The Age of Kings' code.

### Changed

- **Multiplayer:** the protocol number is 43, so this version cannot play against older ones.
- **Converted data:** the data format is 37, so the data is converted again on the first start.

## [0.29.1] - 2026-12-19

### Changed

- **Area damage as in the original:** a mangonel's or cannon's blast hurts less the further a unit is from where it lands, and each unit in it may be missed (the attack's accuracy is the chance); a ram's or other melee blast does full damage but never to your own units. The rules are read from The Age of Kings' code.
- **Multiplayer:** the protocol number is 42, so this version cannot play against older ones.

## [0.29.0] - 2026-12-19

### Added

- **Gather points:** right-click the ground with a building that trains units selected, and the units it trains walk there when they are done.

### Changed

- **Saves:** the save format is 10; a save holds each building's gather point. Older saves load as before.
- **Multiplayer:** the protocol number is 41, so this version cannot play against older ones.

## [0.28.3] - 2026-12-19

### Fixed

- **Trebuchets shoot:** the trebuchet you train had no attack at all. It now has the attack and the range (16) of the unpacked trebuchet, and after it stops it unpacks for 11 seconds before its first shot, the time the original game's code gives it.

### Changed

- **Multiplayer:** the protocol number is 40, so this version cannot play against older ones.
- **Converted data:** the data format is 36, so the data is converted again on the first start.

## [0.28.2] - 2026-12-19

### Fixed

- **Gatherers move on to the same kind of site:** a villager whose berry bush runs out goes to another bush, a fisherman to more fish, a gold miner to more gold; never from berries to a farm or a deer, as in The Age of Kings.
- **Soldiers do not go after scenery:** idle units only pick enemies that can be fought.

### Changed

- **Multiplayer:** the protocol number is 39, so this version cannot play against older ones.
- **Converted data:** the data format is 35, so the data is converted again on the first start.

## [0.28.1] - 2026-12-19

### Changed

- **How far units look by themselves:** an idle soldier looks for enemies, and a villager whose tree or mine runs out looks for another, as far as the unit's search radius in The Age of Kings' data; Fletching and similar technologies raise it.
- **Multiplayer:** the protocol number is 38, so this version cannot play against older ones.
- **Converted data:** the data format is 34, so the data is converted again on the first start.

## [0.28.0] - 2026-12-19

### Changed

- **The right-click follows The Age of Kings' own rules:** what a unit does to what you click comes from the unit's list of tasks in the original data, in the order the original game tries them. Villagers fight enemies they are sent to, militia do not attack trees, and each unit takes the task that the original game gives it for that target.
- **Converted data:** the data format is 33, so the data is converted again on the first start.

## [0.27.0] - 2026-12-19

### Added

- **Gates:** a finished gate lets your own units walk through while it blocks everyone else's, as in The Age of Kings. Before, a gate blocked everybody.

### Changed

- **Multiplayer:** the protocol number is 37, so this version cannot play against older ones.
- **Converted data:** the data format is 32, so the data is converted again on the first start.

## [0.26.3] - 2026-12-19

### Added

- **Volleys:** the Chu Ko Nu shoots three arrows at once (five when elite) and the Longboat four; each flies and can miss on its own.

### Changed

- **Multiplayer:** the protocol number is 36, so this version cannot play against older ones.
- **Converted data:** the data format is 31, so the data is converted again on the first start.

## [0.26.2] - 2026-12-19

### Fixed

- **Fish stay in the water:** a random map put fish all over the land; fish and other sea creatures are now placed in water only (and land things on land).

### Changed

- **Multiplayer:** the protocol number is 35, so this version cannot play against older ones.

## [0.26.1] - 2026-12-19

### Fixed

- **Playing AoK's data:** the game refused the converted Age of Kings data ("relic lists neither melee nor pierce armor") and started the small sandbox instead. The relic has no armour in AoK's data, and the check no longer asks for any.

## [0.26.0] - 2026-12-19

### Added

- **Area damage:** mangonels, bombard cannons, trebuchets and similar weapons hurt every unit around where their shot lands, yours too. Units and most buildings are hurt, scenery is not. An archer still hits only its target.

### Changed

- **Multiplayer:** the protocol number is 34, so this version cannot play against older ones.
- **Converted data:** the data format is 30, so the data is converted again on the first start.

## [0.25.6] - 2026-12-19

### Fixed

- **Cheaper technologies for some civilisations:** the civilisations whose technologies cost 10, 15 or 20 percent less now pay less.

### Changed

- **Multiplayer:** the protocol number is 33, so this version cannot play against older ones.
- **Converted data:** the data format is 29, so the data is converted again on the first start.

## [0.25.5] - 2026-12-19

### Fixed

- **Repair speed:** a villager repairs at the rate the original game gives (12.5 hit points a second), not 1.
- **Farmers, hunters and foragers have their own speeds:** a farmer gets food from a farm at the farmer's rate, a hunter from a carcass at the hunter's, and a forager from berries at the forager's; the Horse Collar, Heavy Plow and hunting bonuses change the right one.

### Changed

- **Multiplayer:** the protocol number is 32, so this version cannot play against older ones.
- **Converted data:** the data format is 28, so the data is converted again on the first start.

## [0.25.4] - 2026-12-19

### Fixed

- **Helping to build:** right-click a building under construction with villagers and they join in building it.
- **After building:** the villagers who finish a farm start farming it, and those who finish a Mill, Lumber Camp or Mining Camp start gathering nearby, as in The Age of Kings.

### Changed

- **Multiplayer:** the protocol number is 31, so this version cannot play against older ones.

## [0.25.3] - 2026-12-19

### Fixed

- **Fish Traps hold their own food:** a Fish Trap holds 700 food, as in the original game, and no longer a farm's amount.

### Changed

- **Multiplayer:** the protocol number is 30, so this version cannot play against older ones.
- **Converted data:** the data format is 27, so the data is converted again on the first start.

## [0.25.2] - 2026-12-19

### Fixed

- **Animations last as long as the rules say:** a swing, a shot or a step is drawn over the time The Age of Kings gives it, so a hit lands when the picture says it does.

### Changed

- **Converted data:** the data format is 26, so the data is converted again on the first start (the sprites are cut again too).

## [0.25.1] - 2026-12-19

### Added

- **Sheep join you:** a wild sheep joins the first player whose unit comes within three tiles of it, as in the original game.

### Changed

- **Multiplayer:** the protocol number is 29, so this version cannot play against older ones.
- **Converted data:** the data format is 25, so the data is converted again on the first start.

## [0.25.0] - 2026-12-19

### Added

- **Relics:** relics lie on the map. Right-click one with a monk selected and the monk picks it up; right-click your Monastery with that monk and the relic stays there. Each relic in a Monastery brings gold. If the monk is killed the relic drops.

### Changed

- **Saves:** the save format is 9. Older saves load as before.
- **Multiplayer:** the protocol number is 28, so this version cannot play against older ones.
- **Converted data:** the data format is 24, so the data is converted again on the first start.

## [0.24.2] - 2026-12-19

### Added

- **Siege unpacks:** trebuchets and other siege weapons that unpack need a few seconds after they stop before they can shoot. The time is a placeholder until it is read from the original game.

### Changed

- **Multiplayer:** the protocol number is 27, so this version cannot play against older ones.
- **Converted data:** the data format is 23, so the data is converted again on the first start.

## [0.24.1] - 2026-12-19

### Added

- **Fishing:** fish and whales swim in the water as sources of food, and fishing ships catch them (15 at a time) and bring the food to a Dock.

### Changed

- **Multiplayer:** the protocol number is 26, so this version cannot play against older ones.
- **Converted data:** the data format is 22, so the data is converted again on the first start.

## [0.24.0] - 2026-12-19

### Added

- **Ships sail:** ships move on water only and land units on land only. Docks stand on the shore, partly in the water, and ships appear on the water beside them. Transport ships carry units: send a unit to the ship at the shore to board, and unload to put them ashore.

### Changed

- **Multiplayer:** the protocol number is 25, so this version cannot play against older ones.
- **Converted data:** the data format is 21, so the data is converted again on the first start.

## [0.23.0] - 2026-12-19

### Added

- **The Market and tribute:** a Market buys and sells 100 food, wood or stone for gold. Each trade moves that price by a little, and it returns to its start when you have bought as much as you sold; the market fee (30 %) is on top of every price. You can send 100 of a resource to another player; the tribute fee is paid on top, not taken from what arrives.
- **Trade carts and cogs:** right-click one of your Markets (or Docks, for cogs) with a trade cart selected, and it shuttles between that building and the nearest other one, bringing gold for the distance each time it arrives.

### Changed

- **Saves:** the save format is 8. Older saves load as before.
- **Multiplayer:** the protocol number is 24, so this version cannot play against older ones.
- **Converted data:** the data format is 20, so the data is converted again on the first start.

## [0.22.4] - 2026-12-19

### Fixed

- **Farm technologies work:** Horse Collar, Heavy Plow and Crop Rotation add food to the farms you build afterwards.
- **Production and building bonuses work:** Conscription makes the Barracks, Archery Range and Stable train faster, the Chinese Town Centre and dock bonuses speed those buildings up, and the Masonry-type builder bonuses speed up construction and repair. Fishing ship bonuses count.
- **Population bonus:** the civilisation bonus that adds room for population counts.

### Changed

- **Multiplayer:** the protocol number is 23, so this version cannot play against older ones.
- **Converted data:** the data format is 19, so the data is converted again on the first start.

## [0.22.3] - 2026-12-19

### Added

- **Ballistics works:** with it, arrows and shots are aimed ahead of a walking target and hit it more often.
- **Minimum range:** siege weapons such as mangonels cannot shoot at what is too close; Murder Holes lets towers and castles shoot closer.

### Changed

- **Multiplayer:** the protocol number is 22, so this version cannot play against older ones.
- **Converted data:** the data format is 18, so the data is converted again on the first start.

## [0.22.2] - 2026-12-19

### Fixed

- **Civilisations pay their own price for technologies:** the Byzantines' cheaper Imperial Age and the Turks' cheaper gunpowder technologies, among others, were left out of the game; now they count.

### Changed

- **Multiplayer:** the protocol number is 21, so this version cannot play against older ones.
- **Converted data:** the data format is 17, so the data is converted again on the first start.

## [0.22.1] - 2026-12-19

### Added

- **Villagers repair buildings:** right-click a damaged building of yours with villagers selected. A villager repairs 1 hit point a second, and a full repair costs half the building's price, paid as it goes; the repair stops when you cannot pay.

### Changed

- **Saves:** the save format is 7. Older saves load as before.
- **Multiplayer:** the protocol number is 20, so this version cannot play against older ones.

## [0.22.0] - 2026-12-19

### Added

- **Monks convert and heal, by The Age of Kings' rules:** right-click an enemy unit with monks selected to make them chant until it joins you; right-click a wounded friend to heal it. A monk needs all of its faith (it recharges between conversions), and your civilisation needs the technologies that unlock converting units (Atonement for monks, Redemption for buildings and siege). The first seconds of the chant never succeed, after the longest one it always does; scouts, light cavalry and ships resist, as do some others. Healing is 2.5 hit points a second, and the Byzantines heal faster. Buildings you convert let everyone inside out.
- **Technologies change what your civilisation can do, not only its units:** conversion enablers, Illumination's faster faith, Atonement and Redemption, and each civilisation's own bonuses to these, now work.

### Changed

- **Saves:** the save format is 6; a save now holds each monk's faith and what monks are doing. Older saves load as before.
- **Multiplayer:** the protocol number is 19, so this version cannot play against older ones.
- **Converted data:** the data format is 16, so the data is converted again on the first start.

## [0.21.1] - 2026-12-19

### Fixed

- **A second Town Centre works:** the Town Centre a villager builds could not train villagers or research Loom and the ages, because the game only gave that to the one a game starts with. Buildings that the data counts as one (a building and its age variants) now train and research the same things.
- **Hand Cannoneers, Bombard Cannons, Scorpions and Cannon Galleons can be unlocked:** their unlocking technologies (Hand Cannon, Bombard Cannon, Scorpion, Cannon Galleon) were missing, so only the Turks could ever train some of them. They are researched at their buildings, as in the original game.

### Changed

- **Multiplayer:** the protocol number is 18, so this version cannot play against older ones.
- **Converted data:** the data format is 15, so the data is converted again on the first start.

## [0.21.0] - 2026-12-19

### Changed

- **The game runs at The Age of Kings' Normal speed:** its game seconds pass 1.5 times as fast as real seconds, so units walk, train, build and gather 1.5 times faster than before, as in the original. Animations keep up. The Definitive Edition rules still run at speed 1 until that game's value is known.
- **Converted data:** the data format is 14, so the data is converted again on the first start.

## [0.20.0] - 2026-12-19

### Changed

- **The game plays by the rules of The Age of Kings:** unit stats, costs, train times, technologies and civilisations now come from the original game's data, and the look and sound stay Definitive Edition's. On the first start the game converts them; it needs the folder of the original install once (`oar-convert convert --aok FOLDER`, which it remembers, or the `OAR_AOK_PATH` variable). The 13 civilisations of the original game are offered; the Definitive Edition's own civilisations and units are kept in its data folder and not offered.
- **`--ruleset de` plays the Definitive Edition rules,** as before, from its own data folder. The two never overwrite each other.
- **Saves know their rules:** save format 5 records which rules a game was played by. Old saves load as Definitive Edition games; load them with `--ruleset de`. A save is never loaded under the other rules, and the message says how to load it.
- **Multiplayer:** the protocol number is 17, so this version cannot play against older ones, and the players must use the same rules.
- **Converted data:** the data format is 13, so the data is converted again on the first start.

### Added

- **Technologies and bonuses change reload time, train time and cost,** as in the original game (for example the cheaper ships of the Shipwright technology and the cheaper houses of one civilisation's bonus).

### Known gaps

- Some effects of the original game's technologies are not mapped yet: smart projectiles (Ballistics), search radius, minimum range, enabling units, changes to resources and to technology cost and time. They are listed in `docs/aok-compat.md`.

## [0.19.0] - 2026-12-19

### Added

- **The host chooses the players and the map:** in the lobby the host can change the number of players (2 to 8, never below the players who joined) and the map (Arabia or Black Forest), and everyone sees the choice. The game is made when the host starts it, with a start for each player on the chosen map.

### Changed

- **Multiplayer:** the protocol number is 16, so this version cannot play against older ones.

## [0.18.0] - 2026-12-19

### Added

- **A lobby for network games:** hosting or joining now opens a lobby over the game. It lists every place with the player's name and civilisation, and which is yours. Each player can change their own civilisation, and everyone sees it at once. The host starts the game when every place is taken. A player who leaves the lobby frees their place for the next one; the players after them move up. A scripted run (`--exit-at`) still starts by itself when full.

### Changed

- **Multiplayer:** the protocol number is 15, so this version cannot play against older ones.

## [0.17.0] - 2026-12-19

### Added

- **Saved games in multiplayer:** host a saved game with `--load SLOT --host PORT`. You play the first player; every other player of the save is a place for someone who joins, and each gets the saved state from the host and continues from the same moment. A game in progress can be saved from the menu in multiplayer too (every player has the same state); loading one is done from the start, by the host.

### Changed

- **Multiplayer:** the protocol number is 14, so this version cannot play against older ones.

## [0.16.1] - 2026-12-19

### Fixed

- **The lobby refuses a player on another game version:** two copies that differ in any of major.minor.patch could start a game together and then drift apart, as a patch release can change the simulation. The host now refuses them and the message names both versions (for example "you have 0.16.1, the host has 0.16.0"). The build number is not compared.

### Changed

- **Multiplayer:** the protocol number is 13, so this version cannot play against older ones.

## [0.16.0] - 2026-12-19

### Added

- **Save and load from the game menu:** F10 or Esc now shows Save game and Load game in a single player game. Save asks for a name or saves over an existing save; Load lists your saves, newest first, with how long the game had run and the version that saved it, and a save that cannot be loaded says why. A loaded game starts paused, with the camera and selection where you left them.

## [0.15.4] - 2026-12-19

### Changed

- **Converting is incremental:** the slow parts of converting the game (sprites, sounds, interface art) are only made again when the game's files or the converter's way of making them changed. A new data format no longer converts them again: the new data folder takes them from the older one (as links, so they take no extra room), which brings a conversion from about two minutes to a second or two. Run `oar-convert convert` again on an unchanged folder and it keeps everything.

## [0.15.3] - 2026-12-19

### Fixed

- **The first start converts the game's data again:** the conversion stopped with a crash ("attempt to add with overflow") when it read the hotkey texts, because the game's data marks a missing text with -1 and the converter added to it. Missing texts are now skipped.

## [0.15.2] - 2026-12-19

### Fixed

- **The computer player reaches the Feudal Age:** it kept spending its food on villagers and soldiers and never had the 500 food the age costs. Now it saves the food once the age is within reach (with the buildings it needs, which it already builds).

## [0.15.1] - 2026-12-19

### Added

- **Zoom keys:** Ctrl and the plus key zoom in, Ctrl and the minus key zoom out, Ctrl+Backspace resets the zoom, as in DE.

## [0.15.0] - 2026-12-19

### Added

- **Control groups and jumps, with DE's keys:** Ctrl+1 to 9 (and 0) make a group of the selected units, 1 to 0 select it, Shift+number adds to it, Ctrl+Shift+number selects it and centres the camera. Ctrl plus a building's letter (Ctrl+B Barracks, Ctrl+M Market and so on) moves the camera to the next building of that kind. `,` goes through the idle military units, Shift+`,` selects them all, Ctrl+`,` selects all military, and Shift+`.` selects all idle villagers.

### Changed

- **Converted data:** the data format is now 12. The game converts it again by itself at the next start.

## [0.14.0] - 2026-12-19

### Added

- **Ages need buildings:** as in DE, the Feudal Age needs two kinds of Dark Age buildings (such as a Mill and a Lumber Camp), the Castle Age two kinds of Feudal buildings, and the Imperial Age a Castle (or a Krepost). The Khmer need no Dark Age buildings for the Feudal Age, as DE's data says. Buildings such as the Market, Archery Range, Stable and Siege Workshop also wait for the building they need (a Mill, a Barracks, a Blacksmith), and units that need a building of yours wait for it.

### Changed

- **Saves:** older saves load as before; the buildings they hold count for the age requirements.
- **Multiplayer:** the protocol number is 12, so this version cannot play against older ones.
- **Converted data:** the data format is now 11. The game converts it again by itself at the next start.

## [0.13.1] - 2026-12-19

### Fixed

- **Towers and other buildings that shoot:** a building that is still being built no longer shoots, and a finished one only picks targets within its range, instead of trying to chase an enemy it can see but not reach.

### Changed

- **Multiplayer:** the protocol number is 11, so this version cannot play against older ones.

## [0.13.0] - 2026-12-19

### Added

- **Arrows that fly:** archers and other ranged units that have a projectile in DE's data now shoot arrows. The arrow leaves after the attack's launch delay, flies at the projectile's speed and hurts only if it lands on the target, so a unit that walks away across the flight dodges it, and a shot can miss by the unit's accuracy and dispersion. An arrow in the air still hurts after its archer died. The game draws these arrows instead of a picture that only looked like one.

### Changed

- **Saves:** the save format is now 4: it holds the arrows in the air. Older saves still load.
- **Multiplayer:** the protocol number is 10, so this version cannot play against older ones.
- **Converted data:** the data format is now 10. The game converts it again by itself at the next start.

## [0.12.3] - 2026-12-18

### Fixed

- **Civilisation scouts:** each player starts with their civilisation's own scout, as in DE: an Eagle Scout for the Aztecs and Mayans, a Camel Scout for the Gurjaras, a Champi Scout for the four South American civilisations (from DE's data, where each civilisation names its scout).

### Changed

- **Multiplayer:** the protocol number is 9, so this version cannot play against older ones.
- **Converted data:** the data format is now 9. The game converts it again by itself at the next start.

## [0.12.2] - 2026-12-18

### Fixed

- **Units trained in two buildings:** DE lets some units train in more than one building, each with its own time. The game kept only the first one. Now the Bulgarian Krepost also trains the Petard, and the Monastery trains the Temple Guard in 25 seconds (28 at the Barracks). Units that DE pairs with a separate unit for the second building (the Goths' Barracks Huskarl, the Sicilians' Donjon Serjeant and spearmen, the Bulgarian Krepost Konnik) keep to their own building, as DE's `sharedbuildings.json` says.

### Changed

- **Multiplayer:** the protocol number is 8, so this version cannot play against older ones.
- **Converted data:** the data format is now 8. The game converts it again by itself at the next start.

## [0.12.1] - 2026-12-18

### Fixed

- **Your own sheep:** right-clicking a sheep that belongs to you (the ones each player starts with) did nothing: the villager walked onto it and stood there. Villagers now slaughter it and gather the meat; soldiers walk to it.

## [0.12.0] - 2026-12-18

### Added

- **The AI hunts:** its idle villagers hunt prey that flees (deer, gazelle...) and livestock, and it builds no farm while such food is near its town centre. It leaves boars and elk alone, as they fight back.
- **Hunting animations:** a hunting villager shows DE's hunter animations: shooting at prey, and butchering and carrying meat from a carcass. Reconvert is automatic at the next start.
- **Death animations:** a killed wild animal plays its death animation, with the carcass under it.
- **Livestock:** sheep, pigs, geese, llamas and cows are now hunted like prey: a villager shoots them and gathers the carcass (100 food for a sheep). They stand still when hit. Claiming them by coming near, as DE does, is not built yet.

### Changed

- **Multiplayer:** the protocol number is 7, so 0.12 cannot play against older versions.
- **Converted data:** the data format is now 7. The game converts it again by itself at the next start.

## [0.11.0] - 2026-12-18

### Added

- **DE's hotkeys:** the command panel follows DE's own default keys, read from the game's data. A villager shows two buttons, economic (Q) and military (W) buildings; opening one shows its buildings with their keys (house Q, mill W, lumber camp R, mining camp E, farm A in the economic menu), and Esc goes back. Town centres, barracks and the other buildings train and research with their own keys. The game reconverts its data on the next start to get them; without them the old keys stay.

### Changed

- **Converted data:** the data format is now 6 (it holds the hotkeys). The game reconverts by itself.
- **Esc** leaves a build menu before it opens the game menu.

## [0.10.0] - 2026-12-18

### Added

- **Hunting:** right-click a deer, gazelle, boar, elk or another wild animal with villagers to hunt it. The villager shoots from range 3 (a small arrow flies; it is only for show until projectiles come), the animal dies into a carcass that holds the food, and the villager gathers it at DE's meat rate (0.41 a second) and takes it to a drop site. Carcasses rot away after the time in DE's data (5 minutes for a deer). Soldiers can attack animals too.
- **Wild animals:** a hit deer, gazelle or other prey runs away from the shooter; a hit boar or elk fights back (DE's data gives them an attack). Live animals hold no food, as in DE. Which direction, how far and for how long prey runs, and whether a boar gives up, are not in DE's data and have not been measured: 8 tiles straight away is a stand-in.

### Changed

- **Wild food:** animals are no longer piles of food that villagers gather from at once, so the AI does not gather them either, until it learns to hunt. Sheep, pigs and other herd animals still are, for now.
- **Multiplayer:** the protocol number is 6, so 0.10 cannot play against older versions.
- **Converted data:** the data format is now 5. The game converts it again by itself at the next start.

## [0.9.0] - 2026-12-18

### Added

- **Stumps:** a felled tree leaves a stump where it stood. The stump lasts 3 minutes and then vanishes, as DE's data says. The game converts its data again by itself at the next start.

### Changed

- **Saves:** the save format is now 3 (the time a stump has left). Saves from formats 1 and 2 still load.
- **Multiplayer:** the protocol number is 5, so 0.9 cannot play against older versions.
- **Converted data:** the data format is now 4. The game converts it again by itself at the next start.

## [0.8.0] - 2026-12-18

### Added

- **The game converts its own data:** at start, if the converted game data is missing or from an older data format, the game converts it again from your Age of Empires II: Definitive Edition install first (a few minutes, shown in the terminal; the window opens afterwards). If no install is found, or converting fails, it plays the sandbox and says why on the start screen. A folder you give with `--data` is used as it is.

### Changed

- **Data folders:** converted data now lives in a folder for each data format (`de2-f3`), so builds of different versions no longer convert over each other. The game keeps its own folder and the newest other one, removes older ones (several GB each) and moves an old unnumbered `de2` folder of the right format instead of converting again.
- **Start screen:** the warning line is under the title, where it is not cut off.

## [0.7.0] - 2026-12-18

### Changed

- **Attacks:** after a hit, a unit finishes its attack animation before it chases a target that has moved away (the animation's length comes from DE's data). Reconvert the game data to get it.
- **Multiplayer:** the protocol number is 4, so 0.7 cannot play against older versions.
- **Converted data:** the data format is now 3. Old data is refused with a message to reconvert.

## [0.6.0] - 2026-12-18

### Added

- Black Forest, a random map of dense forest with clearings for the players: start with `--map black_forest`.

## [0.5.0] - 2026-12-18

### Added

- **Garrisons:** villagers, infantry, archers and cavalry can go inside town centres, castles and towers: right-click the building with them selected, and press Unload to let them out. They count towards your population, and come out when the building falls. The panel shows how full it is. Reconvert the game data to get garrisons. Siege and monks stay out. DE's text confirms archers and villagers garrison in town centres; which other kinds enter which building is not checked yet.
- **Window title:** "Age of Rust - version".

### Changed

- **Saves:** the save format is now 2 (units inside buildings). Saves from format 1 still load.
- **Multiplayer:** the protocol number is 3, so 0.5 cannot play against older versions.
- **Converted data:** the data format is now 2. Old data is refused with a message to reconvert.

## [0.4.0] - 2026-12-18

### Added

- **List of players** above the minimap, each with a number tag and name in their colour, and their civilisation for the others. Defeated players are marked.
- **Control groups:** DE's button for them is there as a placeholder with the tooltip "Not implemented yet". Reconvert to get its art.

## [0.3.2] - 2026-12-18

### Fixed

- **Random maps:** objects keep their distance from the map's edge, as DE's scripts ask.

## [0.3.1] - 2026-12-18

### Fixed

- **Multiplayer:** a game on 0.3.0 and one on 0.2.0 no longer start together and then drift apart: 0.3.0 changed the simulation and added a command, so the lobby's protocol number went from 1 to 2 and refuses the older version.

## [0.3.0] - 2026-12-18

### Added

- **DE's interface:** the HUD is built from DE's own art in the style of your civilisation: the top bar with resource slots, population, idle villagers and the age shield and bar; the command panel and the parchment selection panel; the minimap in its frame with the four corner buttons; and the menu buttons with your civilisation's tech tree crest. Buttons that DE has and the game does not yet are there with the tooltip "Not implemented yet". Text uses DE's Century font. Reconvert to get the art and fonts (`oar-convert convert --no-sprites`).
- **Clickable buttons:** build, train and research buttons with DE's icons, hotkeys and costs, dimmed when you cannot afford them or have not unlocked them; the full build menu in pages; a button to reseed an emptied farm; a row of icons for a building's queue.
- **Click to look:** a click on anything you see, such as an enemy, an animal, a tree or a mine, shows its figures in the selection panel.
- **Economy:** emptied farms stay and can be reseeded for their price, and the computer reseeds its own. The idle villager button and the `.` key select the next idle villager.
- **Chopped trees fall** and fade instead of vanishing.
- **Single player options:** `--civ NAME` picks your civilisation and `--enemy NAME[:COUNT]` puts enemy units next to your town centre.
- **Version:** shown on the start screen.
- **Converted data has a format number** (`format.txt`): data of another format is refused with a message to reconvert.

### Fixed

- A town centre vanished from the screen while it was shooting.
- On DE's random maps each player's villagers and scout were scattered across the map; they now start next to the town centre, as in DE.
- Villagers whose site ran out could walk to the enemy's farms.

## [0.2.0] - 2026-12-18

### Added

- **Saved games:** a single-player game can be saved to a named slot with `--exit-at TICK --save NAME` and continued with `--load NAME`, paused. With `--exit-at` a loaded game runs on to that tick first. Save and load screens in the menu come later.
- **Saves keep working across versions:** every save loads in all later versions of the same major version. A save from another major version is shown as incompatible, with both versions named; one from a newer format is refused with "update the game".

## [0.1.0] - 2026-12-18

The first versioned release: everything built so far, as the baseline.

### Added

- **Converter:** reads an installed AoE2 DE and writes game data, sprites, terrain, sounds, music, ambience and maps to the user's data folder.
- **Simulation:** deterministic lockstep on fixed ticks with fixed-point numbers, state checksums and replays; flow-field pathfinding.
- **Economy:** gathering, drop-off, construction, training and population; food from foragers.
- **Combat:** melee and ranged fights, death and defeat. Attacks and armour use DE's classes with bonus damage, and technologies and civilisation bonuses change them as in DE.
- **Technologies and civilisations:** ages, research and civilisation bonuses from DE's data.
- **Multiplayer:** lobby and lockstep play over the network, with desync detection.
- **Presentation:** fog of war, minimap, HUD, start menu, sprites, terrain, sounds and music with volume settings.
- **Random maps and AI:** Arabia and a skirmish AI.
- **Performance:** a faster simulation, culled sprites, chunked terrain and a frame-time benchmark.
- **Version:** shown in the window title and by `oar-game --version`.
