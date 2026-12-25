# Incremental for Horizon

A native mod for [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft Java 26.3. It supplies the
mechanics an "escape the rooms" EMC adventure pack needs: you start in a sealed room in adventure mode, turn
items into EMC, and climb until you can break out.

It was written so that the 1.12.2 pack [IncrementalCraft](https://www.curseforge.com/minecraft/modpacks/incrementalcraft)
can be played on Horizon (see [incrementalcraft-horizon](https://github.com/torinsapp/incrementalcraft-horizon)).
It is not a port of any Java mod: the code, names, ids and textures are its own, and no file of a Java mod or
of the pack is in this repository. Unofficial: not made or endorsed by the pack's author or by the authors of
the mods that pack uses.

| | |
|---|---|
| Horizon mod id | `incremental` |
| Kind | native mod (Rust, `api = "0.2"`) |
| Built against | Horizon Nightly 2026-12-20 (`c666da0`), game 26.3 |
| Status | playable; checked in game station by station (see below) |
| Licence | none chosen yet |

## What it adds

- **Transmutation Table** and **Pocket Transmutation Tablet**: a chest-style menu. Click an item in your inventory
  to burn it for EMC and learn it (right click: one item). Click a learned item to buy one (right click: 16, shift:
  a stack). Burning the **Tome of Everything** teaches every item that has a value.
- **Personal EMC Link**: whatever a hopper, duct or machine hands it becomes its owner's EMC, and so does what its
  owner puts in its slots. Nothing is learned that way.
- **Endless Drawer**: never runs out of its one item. Hoppers and ducts take from it. **Item Ducts** with a **Servo**
  (8 items every 3 seconds) or a **High-Speed Servo** (64 every half second) carry the items to machines, links,
  crates and chests. An **Item Conduit** moves 4 items every 11 ticks by itself and is switched on and off by a
  click.
- **Endless Energy Cell** and **Energy Ducts**: power for every machine the ducts touch. It goes through Horizon's own
  energy interface, so other mods' cables can feed these machines and this cell can feed theirs.
- **Powered Furnace**, **Crusher** and **Alloy Smelter**: each has a screen with its slots, its power, its progress and
  an Output button that sends what it makes into the block below. Machine kits, the Ore Doubling Augment,
  capacitors and Grinding Balls are fitted with a right click; all but the kits also go in through the screen.
  Without a capacitor a crusher or a smelter does nothing.
- **Mana Pool** (changes items thrown into it), **Open Crate** (drops what it is given), **Item Collector** (sweeps
  items within five blocks into the link beside it), **Matter Pedestal** with a **Watch of Hours** (speeds up machines,
  collectors and flowers within four blocks).
- **Fading Collector** and **EMC Flower**: EMC every second for whoever placed them, kept for them while they are away.
- **Catalyst Stone** and three fuels, dark and red matter, twelve tiers of matter, hammers and picks for the blocks a
  room is made of.
- **Room Guide**: a menu of chapters and entries with tasks and rewards, how each block works, and what the machines
  make.
- Commands: `/emc`, `/guide`; for operators `/incremental room`, `/incremental info`, `/incremental emc <n>`.

Recipe viewers such as JEI for Horizon also show the recipes a pack brings in its own data pack.

## Values

EMC follows the usual equivalent-exchange scale, and no recipe of the mod makes EMC out of nothing (`src/vanilla.rs`
holds the vanilla items):

| | EMC |
|---|---|
| cobblestone, dirt, stone | 1 |
| string / redstone / coal / glowstone dust | 12 / 64 / 128 / 384 |
| copper / iron, tin / silver, lead / gold ingot | 128 / 256 / 512 / 2,048 |
| diamond / emerald | 8,192 / 16,384 |
| ores and metal dusts | none: smelt them first |
| dense coal / radiant fuel / eternal fuel | 512 / 2,048 / 8,192 |
| dark matter / red matter | 139,264 / 466,944 |
| time watch | 568,512 |
| magenta matter | 1,449,984, and each tier after it nine times the one before |
| fading collector | 671,088,640 a second |
| EMC flower | 48,000,000,000,000 a second |

The machines' numbers, in RF:

| | Power | Time |
|---|---|---|
| Powered Furnace | 2,000 an item, 1,500 a dust; 20, 30, 40, 50 or 60 a tick at tier 0 to 4 | 5 seconds an item at tier 0, 1.7 at tier 4 |
| with an Ore Doubling Augment (tier 1 and up) | half as much again | two ingots from each ore, and it takes nothing but ores |
| Crusher | 3,600 an ore; 30 a tick with a Capacitor, 150 with a Dense Capacitor | 6 seconds an ore, 1.2 with the dense one |
| Alloy Smelter | 2,000 an item, up to three at once; the same capacitors | 10 seconds for three, 2 with the dense one |

- A machine stores power and takes in four times what it uses. A furnace slows down as its store runs low.
- A Grinding Ball makes an ore cost 0.7 of the power, by-products 2.4 times as likely, and gives everything twice in
  40 of 100 cases. One lasts about 30 ores.
- A Watch of Hours gives machines 18 extra turns a tick, but power still comes in once a tick: they end up about
  four times as fast. Collectors and flowers become exactly 19 times as fast. Ducts, servos and conduits do not.

## A pack's files

The mod reads four optional things from `config/incremental/` in the game folder:

| File | What it is |
|---|---|
| `layout.txt` | the room: `spawn x y z`, `b x y z <block state>`, `drawer x y z <item>`, `items x y z <slot> <count> <item>`, `int x y z <key> <value>`. Built once at 0, 200, 0 in the Overworld when a new player joins. |
| `guide.txt` | the guide's chapters and entries, tab-separated (`chapter`, `quest`, `icon`, `text`, `dep`, `task`, `reward`). |
| `emc.txt` | `<item id> <value>` lines over the built-in EMC table; 0 means the item cannot be burned or learned. |
| `recipes/*.json` | 26.3 recipe files, loaded as `incremental:pack/<name>` (a data pack does the same). |

Without them the mod still works as blocks and items in any world.

## Build

`tools/gen_content.py` (needs Pillow) writes `assets/` and the generated parts of `data/` from one table.
`tools/dev_install.py` packs the folder as `incremental.hmod` into a Horizon instance and asks the launcher to
build it; native mods have to be allowed on that launcher (`--trust-native-code`).

## What was checked

On the Nightly above, in a real game, station by station with items given by command. That is not one unassisted run
from start to finish, and it was not tried in multiplayer.

- The room builds once, with its chests, hoppers and power line, in an empty world, and a new player lands in it in
  adventure mode. The start room's two hoppers feed a link placed under them.
- The machines, tick by tick: power used and time taken by furnaces of tier 0, 3 and 4 with and without the
  augment, crushers and smelters with both capacitors, by-products over 832 ores, a power line cut and joined
  again, a watch.
- Their screens by hand: every slot, shift-click, things that do not belong there, the Output button.
- Servos, conduit, hoppers, crates, pools and collectors; a line of 59 ducts; the EMC a chain makes, to the last
  point; Fading Collector and EMC Flower at their stated rates, alone and beside a watch.
- What breaking a block gives back: a servo, a watch, what a machine holds and has under way, a drawer's item, a
  furnace's tier.
- The three hammers, the Glass Pick, the Charged Terra Pick and the Red Matter Maul on the blocks they are for.
- Every entry of the guide in order, with the items in hand. The last ones turn on survival mode.
- Dying before and after the last quest, with a bed, without one and with one that is gone.
- EMC, machines, room and guide after saving and loading the world.
