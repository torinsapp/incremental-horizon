# Incremental for Horizon

A native mod for [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition. It supplies the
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
| Works on | Horizon Nightly 2026-12-20 (`c666da0`), for Minecraft 26.3, and on no other. The launcher does not offer it any more: [how to get it](https://github.com/torinsapp/incrementalcraft-horizon#getting-that-nightly). The mod has not been moved to the Nightlies for Minecraft 26.4.1 yet. |
| Status | playable; checked in game, see below |
| Licence | none chosen yet |

## What it adds

- **Transmutation Table** and **Pocket Transmutation Tablet**: a chest-style menu. Click an item in your inventory
  to burn it for EMC and learn it (right click: one item). Click a learned item to buy one (right click: 16, shift:
  a stack). Burning the **Tome of Everything** teaches every item that has a value.
- **Personal EMC Link**: whatever a hopper, duct or machine hands it becomes its owner's EMC, and so does what its
  owner puts in its slots. Nothing is learned that way.
- **Endless Drawer**: never runs out of its one item. Hoppers and ducts take from it. **Item Ducts** with a **Servo**
  (8 items every 3 seconds) or a **High-Speed Servo** (64 every half second) carry the items to machines, links,
  crates and chests. An **Item Conduit** moves 4 items every 11 ticks by itself; a click on the one that touches the
  drawer switches the line on and off.
- **Endless Energy Cell** and **Energy Ducts**: power for every machine the ducts touch. It goes through Horizon's own
  energy interface, so other mods' cables can feed these machines and this cell can feed theirs.
- **Powered Furnace**, **Crusher** and **Alloy Smelter**: each has a screen with its slots, its power, its progress and
  an Output button that sends what it makes into the block below. Machine kits, the Ore Doubling Augment,
  capacitors and Grinding Balls are fitted with a right click; all but the kits also go in through the screen.
  Without a capacitor a crusher or a smelter does nothing.
- **Mana Pool** (changes items thrown into it), **Open Crate** (drops what it is given), **Matter Pedestal** with a
  **Watch of Hours** (speeds up machines, Fading Collectors and EMC Flowers within four blocks).
- **Item Collector**: sweeps items within five blocks into the link beside it. It leaves an item lying for two and a
  half seconds, so that you can pick it up yourself, and never takes servos, watches or blocks that can be put back.
  A click switches it off and on.
- **Fading Collector** and **EMC Flower**: EMC every second for whoever placed them, as long as a player is near enough
  to keep the place running. What they make while their owner is offline waits in the block.
- **Catalyst Stone** and three fuels, dark and red matter, twelve tiers of matter, hammers and picks for the blocks a
  room is made of.
- **Room Guide**: a menu of chapters and entries with tasks and rewards, how each block works, and what the machines
  make.
- Commands: `/emc`, `/guide`; for operators `/incremental room` (back to your own room), `/incremental info`,
  `/incremental emc <n>`.

The crafting table's recipe book knows every pattern of the mod and of the pack from the start (of a data pack with a
namespace of its own, those that make an item of this mod). Recipe viewers such as JEI for Horizon show them too.

## Values

EMC follows the usual equivalent-exchange scale (`src/vanilla.rs` holds the vanilla items):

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
  four times as fast (a Powered Furnace 19 times, if the watch reaches the Endless Energy Cell too). Fading Collectors
  and flowers become exactly 19 times as fast. Item Collectors, ducts, servos and conduits stay as they are.

## A pack's files

The mod reads four optional things from `config/incremental/` in the game folder:

| File | What it is |
|---|---|
| `layout.txt` | the room: `spawn x y z`, `b x y z <block state>`, `drawer x y z <item>`, `items x y z <slot> <count> <item>`, `int x y z <key> <value>`. Every new player gets one of their own (see below). |
| `guide.txt` | the guide's chapters and entries, tab-separated (`chapter`, `quest`, `icon`, `text`, `dep`, `task`, `reward`). Up to 7 chapters of up to 45 entries. |
| `emc.txt` | `<item id> <value>` lines over the built-in EMC table; 0 means the item cannot be burned or learned. |
| `recipes/*.json` | 26.3 recipe files, loaded as `incremental:pack/<name>` (a data pack does the same). |

Without them the mod still works as blocks and items in any world.

The first player's room stands at 0, 200, 0 in the Overworld, and each further player's 1,024 blocks east of the last.
It is made for an empty Overworld: nothing is cleared where a room goes. A player comes back to their own room after a
death without a bed. What they carried stays where they died, as in any world, unless the game rule `keep_inventory` is
on. They are kept in adventure mode until the guide sets them free; the host of a world with commands and a server's
operators may choose survival mode, until they next join. The world's spawn point is moved away from the rooms, because
a server lets only its operators touch anything near it.

## Build

`tools/gen_content.py` (needs Pillow) writes `assets/` and the generated parts of `data/` from one table.
`tools/dev_install.py` packs the folder as `incremental.hmod` into a Horizon instance and has the launcher build it on
the Nightly named above. That allows native mods on the launcher (`--trust-native-code`). It looks for the launcher on
the PATH, in the folder its Windows setup uses and in Downloads; `HORIZON_LAUNCHER` names another place. Both need
Python 3.10 or newer.

## What was checked

On the Nightly above, in a real game.

**The pack from start to finish.** A script played IncrementalCraft in a new world until it was in survival mode, with
nothing but what the rooms give: no item, block or EMC came from a command. It moved by teleport and fast-forwarded the
waiting. That took just under 26 minutes by the guide's own clock, and all 29 entries of the guide were done. Nobody has
played it by hand from start to finish yet.

**Several players**, each with a game of their own, in one shared world on one computer (up to three at a time; not on a
dedicated server). Everybody gets a whole room, sees all of it and is kept in adventure mode. EMC is kept apart. Two
players at one furnace see the same. After a death or a fall into the void, a player is back in their own room with
their EMC and what they have learned (tested with `keep_inventory` on); after leaving and coming back they have
everything they had. Somebody who joins for the first time while all others are in the Nether, after the game was
killed, or in a world of version 0.2.0 gets a room of their own as well.

**Station by station**, with items given by command:

- The machines, tick by tick: power used and time taken by furnaces of tier 0, 3 and 4 with and without the
  augment, crushers and smelters with both capacitors, by-products over 832 ores, a power line cut and joined
  again, a watch.
- Their screens by hand: every slot, shift-click, things that do not belong there, the Output button.
- Servos, conduit, hoppers, crates, pools and collectors; a line of 59 ducts; the EMC a chain makes, to the last
  point; Fading Collector and EMC Flower at their stated rates, alone and beside a watch.
- What breaking a block gives back: a servo, a watch, what a machine holds and has under way, a drawer's item, a
  furnace's tier.
- The three hammers, the Glass Pick, the Charged Terra Pick and the Red Matter Maul on the blocks they are for.
- Dying before and after the last quest, with a bed, without one and with one that is gone.
- EMC, machines, room and guide after saving and loading the world.
