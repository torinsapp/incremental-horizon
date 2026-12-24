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
| Status | playable; checked in game only lightly (see below) |
| Licence | none chosen yet |

## What it adds

- **Stone table** and **pocket table**: a chest-style menu. Click an item in your inventory to burn it for EMC
  and learn it (right click: one item). Click a learned item to buy one (right click: 16, shift: a stack).
- **Personal EMC link**: a block that turns whatever is pushed into it into its owner's EMC.
- **Source drawer**: an endless supply of one item. **Item duct** with a **servo** (8 items every 3 seconds) or
  **fast servo** (64 every half second) pulls from a drawer next to it and pushes through connected ducts into
  machines, links and crates.
- **Furnace**, **crusher**, **alloy smelter**: right click with items to load, with an empty hand to unload.
  Output drops into the block below. No power is needed, but each machine works at the pace its tier, capacitor
  and upgrades give it. Grinding balls in a crusher give more dust for less work.
- **Mana pool** (changes thrown items), **open crate** (drops items below it), **item collector** (sweeps items
  near it into a link), **pedestal** with a **time watch** (19 times the speed for machines, ducts and
  collectors within four blocks).
- **EMC collector** and **EMC flower**: EMC every second for whoever placed them.
- **Catalyst stone** and three fuels, dark and red matter, twelve tiers of **matter**, hammers and picks for
  the blocks a room is made of.
- **Room guide**: a menu of chapters and entries with tasks and rewards.
- Commands: `/emc`, `/guide`; for operators `/incremental room`, `/incremental info`, `/incremental emc <n>`.

## Values

EMC follows the usual equivalent-exchange scale, and every recipe of the mod costs exactly what it makes:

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

Machines: a furnace takes 5 seconds an item bare and 1 second at the top tier; the ore augment doubles ore
and adds half the time. A crusher takes 6 seconds an ore with a capacitor and 1.2 with a dense one; a
grinding ball gives 1.4 times the dust, 2.4 times the chance of a by-product and takes 0.7 of the time, and
lasts about 30 ores.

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

On the Nightly above, in a real game: the mod builds; the room builds and a new player lands in it in adventure
mode with the guide; drawer, stone table (burn, learn, buy), servo and duct, furnace and link produce EMC; ores,
dusts and red matter blocks are refused by the table while a time watch and matter give their values; the
catalyst stone stays in the grid; a crusher with a capacitor and grinding balls feeds an alloy smelter and a
link through a conduit; a guide entry gives its reward. Not played: the pool, crate, collector, pedestal, EMC
collector and flower, the later tools, and the rooms from start to finish.
