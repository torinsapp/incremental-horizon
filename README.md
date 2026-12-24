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
- **Source drawer**: an endless supply of one item. **Item duct** with a **servo** or **fast servo** pulls from
  a drawer next to it and pushes through connected ducts into machines, links and crates.
- **Furnace**, **crusher**, **alloy smelter**: right click with items to load, with an empty hand to unload.
  Upgrade kits, an ore augment, capacitors and grinding balls make them faster or give more. Output drops
  into the block below. No power is needed.
- **Mana pool** (changes thrown items), **open crate** (drops items below it), **item collector** (sweeps items
  near it into a link), **pedestal** with a **time watch** (speeds up machines and collectors near it).
- **EMC collector** and **EMC flower**: EMC every second for whoever placed them.
- Twelve tiers of **matter**, dark and red matter, hammers and picks for the blocks a room is made of.
- **Room guide**: a menu of chapters and entries with tasks and rewards.
- Commands: `/emc`, `/guide`; for operators `/incremental room`, `/incremental info`, `/incremental emc <n>`.

## A pack's files

The mod reads four optional things from `config/incremental/` in the game folder:

| File | What it is |
|---|---|
| `layout.txt` | the room: `spawn x y z`, `b x y z <block state>`, `drawer x y z <item>`, `items x y z <slot> <count> <item>`, `int x y z <key> <value>`. Built once at 0, 200, 0 in the Overworld when a new player joins. |
| `guide.txt` | the guide's chapters and entries, tab-separated (`chapter`, `quest`, `icon`, `text`, `dep`, `task`, `reward`). |
| `emc.txt` | `<item id> <value>` lines over the built-in EMC table; 0 means the item cannot be burned or learned. |
| `recipes/*.json` | 26.3 recipe files, loaded as `incremental:pack/<name>`. |

Without them the mod still works as blocks and items in any world.

## Build

`tools/gen_content.py` (needs Pillow) writes `assets/` and the generated parts of `data/` from one table.
`tools/dev_install.py` packs the folder as `incremental.hmod` into a Horizon instance and asks the launcher to
build it; native mods have to be allowed on that launcher (`--trust-native-code`).

## What was checked

On the Nightly above, in a real game: the mod builds; the room builds and a new player lands in it in adventure
mode with the guide; drawer, stone table (burn, learn, buy), servo and duct, furnace and link produce EMC; a
pack recipe crafts with its adventure-mode placement rule; a guide entry gives its reward. Nothing beyond the
first room has been played: the crusher, alloy smelter, pool, crate, collector, pedestal, EMC collector and
flower, the later tools and the balance of the later tiers are untested.
