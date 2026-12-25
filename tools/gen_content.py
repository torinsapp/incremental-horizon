"""Generate this mod's declared content from one table: block and item declarations, models,
blockstates, item definitions, loot tables, the pickaxe tag, the creative tab, menu types,
en_us.json, procedural 16x16 textures and the parts of the machine screens (all drawn here; no
art from any other mod).

    python tools/gen_content.py   (needs Pillow)

Rewrites assets/incremental and the generated parts of data/. The mod's own recipes are in the RECIPES table below.
"""
import json, random, shutil
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
NS = "incremental"

# id, name, style, colour, extra
BLOCKS = [
    ("stone_table", "Transmutation Table", "machine", (120, 120, 132), {"glyph": "T", "accent": (190, 80, 220)}),
    ("emc_link", "Personal EMC Link", "machine", (60, 60, 70), {"glyph": "L", "accent": (255, 190, 40)}),
    ("source_drawer", "Endless Drawer", "machine", (150, 110, 70), {"glyph": "D", "accent": (240, 230, 200)}),
    ("item_duct", "Item Duct", "duct", (170, 170, 175), {"accent": (90, 90, 96)}),
    ("conduit", "Item Conduit", "duct", (70, 72, 80), {"accent": (90, 200, 120)}),
    ("furnace", "Powered Furnace", "machine", (128, 128, 134), {"glyph": "F", "accent": (240, 120, 40)}),
    ("crusher", "Crusher", "machine", (96, 100, 110), {"glyph": "C", "accent": (120, 200, 240)}),
    ("alloy_smelter", "Alloy Smelter", "machine", (96, 100, 110), {"glyph": "A", "accent": (250, 200, 80)}),
    ("open_crate", "Open Crate", "machine", (160, 125, 80), {"glyph": "O", "accent": (90, 60, 30)}),
    ("mana_pool", "Mana Pool", "machine", (190, 190, 200), {"glyph": "P", "accent": (60, 200, 240)}),
    ("item_collector", "Item Collector", "machine", (70, 110, 90), {"glyph": "I", "accent": (200, 255, 200)}),
    ("pedestal", "Matter Pedestal", "machine", (40, 30, 50), {"glyph": "M", "accent": (200, 40, 40)}),
    ("emc_collector", "Fading Collector", "machine", (50, 50, 60), {"glyph": "E", "accent": (230, 230, 120)}),
    ("emc_flower", "EMC Flower", "machine", (30, 40, 30), {"glyph": "W", "accent": (255, 80, 200)}),
    ("tin_ore", "Tin Ore", "ore", (200, 215, 225), {}),
    ("silver_ore", "Silver Ore", "ore", (225, 240, 250), {}),
    ("tin_block", "Block of Tin", "plain", (190, 205, 215), {}),
    ("lead_block", "Block of Lead", "plain", (100, 105, 135), {}),
    ("silver_block", "Block of Silver", "plain", (220, 232, 240), {}),
    ("infused_block", "Block of Infused Steel", "plain", (70, 150, 230), {}),
    ("elder_block", "Elder Block", "plain", (240, 120, 190), {}),
    ("terra_block", "Terra Block", "plain", (90, 220, 90), {"hardness": 4.0}),
    ("dark_matter_block", "Dark Matter Block", "plain", (36, 20, 48), {"hardness": 4.0}),
    ("red_matter_block", "Red Matter Block", "plain", (150, 16, 24), {"hardness": 5.0}),
    ("energy_cell", "Endless Energy Cell", "machine", (110, 40, 44), {"glyph": "Z", "accent": (255, 110, 80)}),
    ("energy_duct", "Energy Duct", "duct", (74, 60, 64), {"accent": (235, 70, 56)}),
]

MATTER = [("magenta", (230, 60, 200)), ("pink", (250, 150, 190)), ("purple", (150, 60, 200)),
          ("violet", (110, 70, 230)), ("blue", (50, 80, 220)), ("cyan", (40, 190, 210)),
          ("green", (50, 160, 60)), ("lime", (150, 230, 50)), ("yellow", (245, 225, 60)),
          ("orange", (245, 150, 40)), ("white", (240, 240, 240)), ("fading", (120, 120, 110))]

ITEMS = [
    ("tin_ingot", "Tin Ingot", "ingot", (200, 215, 225), {}),
    ("silver_ingot", "Silver Ingot", "ingot", (228, 240, 248), {}),
    ("lead_ingot", "Lead Ingot", "ingot", (100, 105, 135), {}),
    ("nickel_ingot", "Nickel Ingot", "ingot", (225, 220, 170), {}),
    ("iron_dust", "Iron Dust", "dust", (215, 215, 215), {}),
    ("copper_dust", "Copper Dust", "dust", (225, 130, 80), {}),
    ("tin_dust", "Tin Dust", "dust", (200, 215, 225), {}),
    ("gold_dust", "Gold Dust", "dust", (250, 215, 60), {}),
    ("silver_dust", "Silver Dust", "dust", (228, 240, 248), {}),
    ("lead_dust", "Lead Dust", "dust", (100, 105, 135), {}),
    ("nickel_dust", "Nickel Dust", "dust", (225, 220, 170), {}),
    ("silicon", "Silicon", "ingot", (70, 70, 84), {}),
    ("charged_dust", "Charged Dust", "dust", (110, 120, 130), {}),
    ("capacitor", "Capacitor", "card", (200, 150, 60), {}),
    ("dense_capacitor", "Dense Capacitor", "card", (80, 220, 200), {}),
    ("grinding_ball", "Grinding Ball", "orb", (60, 60, 70), {}),
    ("servo", "Servo", "ring", (180, 60, 50), {}),
    ("fast_servo", "High-Speed Servo", "ring", (60, 190, 200), {}),
    ("kit_advanced", "Advanced Machine Kit", "card", (240, 120, 60), {}),
    ("kit_elite", "Elite Machine Kit", "card", (60, 200, 190), {}),
    ("kit_elite_conversion", "Elite Conversion Kit", "card", (130, 240, 230), {}),
    ("ore_augment", "Ore Doubling Augment", "card", (230, 200, 90), {}),
    ("ghost_ingot", "Ghost Ingot", "ingot", (150, 220, 250), {}),
    ("infused_thread", "Infused Thread", "thread", (120, 220, 250), {}),
    ("infused_dust", "Infused Dust", "dust", (90, 200, 250), {}),
    ("infused_ingot", "Infused Steel Ingot", "ingot", (70, 150, 230), {}),
    ("infused_cloth", "Infused Cloth", "cloth", (150, 225, 250), {}),
    ("mana_slate", "Mana Slate", "tablet", (80, 190, 240), {"stack": 1}),
    ("spring_sash", "Spring Sash", "cloth", (240, 200, 70), {"stack": 1}),
    ("repair_charm", "Repair Charm", "orb", (230, 230, 240), {"stack": 1}),
    ("binding_dust_low", "Low Binding Dust", "dust", (120, 200, 120), {}),
    ("binding_dust_medium", "Medium Binding Dust", "dust", (90, 200, 220), {}),
    ("binding_dust_high", "High Binding Dust", "dust", (120, 110, 230), {}),
    ("sated_chestplate", "Chestplate of Plenty", "armor", (220, 60, 160), {"stack": 1}),
    ("time_watch", "Watch of Hours", "watch", (230, 200, 90), {"stack": 1}),
    ("catalyst_stone", "Catalyst Stone", "orb", (200, 40, 60), {"stack": 1, "remainder": True}),
    ("dense_coal", "Dense Coal", "ingot", (60, 50, 50), {}),
    ("radiant_fuel", "Radiant Fuel", "ingot", (230, 110, 40), {}),
    ("eternal_fuel", "Eternal Fuel", "ingot", (250, 240, 200), {}),
    ("dark_matter", "Dark Matter", "orb", (48, 26, 64), {}),
    ("red_matter", "Red Matter", "orb", (170, 20, 30), {}),
    ("pocket_table", "Pocket Transmutation Tablet", "tablet", (190, 80, 220), {"stack": 1}),
    ("tome", "Tome of Everything", "book", (120, 40, 160), {"stack": 1}),
    ("guide", "Room Guide", "book", (60, 130, 200), {"stack": 1}),
    ("iron_hammer", "Iron Hammer", "hammer", (215, 215, 215), {"template": "minecraft:iron_pickaxe"}),
    ("diamond_hammer", "Diamond Hammer", "hammer", (90, 230, 220), {"template": "minecraft:diamond_pickaxe"}),
    ("platinum_hammer", "Platinum Hammer", "hammer", (170, 215, 250), {"template": "minecraft:netherite_pickaxe"}),
    ("glass_pick", "Glass Pick", "pick", (200, 235, 245), {"template": "minecraft:iron_pickaxe"}),
    ("terra_pick", "Terra Pick", "pick", (90, 220, 90), {"template": "minecraft:netherite_pickaxe"}),
    ("terra_pick_charged", "Charged Terra Pick", "pick", (160, 255, 120), {"template": "minecraft:netherite_pickaxe"}),
    ("matter_maul", "Red Matter Maul", "hammer", (170, 20, 30), {"template": "minecraft:netherite_pickaxe"}),
] + [(f"matter_{n}", f"{n.capitalize()} Matter", "orb", c, {}) for n, c in MATTER]

GLYPHS = {
    "T": ["#####", "..#..", "..#..", "..#..", "..#.."], "L": ["#....", "#....", "#....", "#....", "#####"],
    "D": ["####.", "#...#", "#...#", "#...#", "####."], "F": ["#####", "#....", "###..", "#....", "#...."],
    "C": [".####", "#....", "#....", "#....", ".####"], "A": [".###.", "#...#", "#####", "#...#", "#...#"],
    "O": [".###.", "#...#", "#...#", "#...#", ".###."], "P": ["####.", "#...#", "####.", "#....", "#...."],
    "I": ["#####", "..#..", "..#..", "..#..", "#####"], "M": ["#...#", "##.##", "#.#.#", "#...#", "#...#"],
    "E": ["#####", "#....", "###..", "#....", "#####"], "W": ["#...#", "#...#", "#.#.#", "##.##", "#...#"],
    "Z": ["..##.", ".##..", "#####", "..##.", ".##.."],
}

# The menu types of the blocks with a screen: slots of the block, the numbers the screen shows, and
# the slots players only take from. `src/works.rs` and `src/link.rs` say what each is for.
MENUS = {
    "furnace": {"slots": 3, "data_slots": 10, "results": [1]},
    "crusher": {"slots": 7, "data_slots": 10, "results": [1, 2, 3, 4]},
    "alloy_smelter": {"slots": 5, "data_slots": 10, "results": [3]},
    "emc_link": {"slots": 18, "data_slots": 9, "results": []},
}

# What the screens draw besides the game's own panel and slots: an arrow, empty and full, and
# the outline of what goes in a special slot.
ARROW = ["........................", "...............##.......", "...............###......", "...............####.....",
         "...............#####....", ".###################....", ".####################...", ".#####################..",
         ".#####################..", ".####################...", ".###################....", "...............#####....",
         "...............####.....", "...............###......", "...............##.......", "........................"]
SLOT_ICONS = {"slot_ball": "orb", "slot_card": "card"}

SHAPES = {
    "ingot": ["................", "................", "................", "................", "......########..",
              ".....#oooooooo#.", "....#oooooooo##.", "...#oooooooo#+#.", "..#oooooooo#++#.", ".#########+++#..",
              ".#++++++++#+#...", ".#++++++++##....", ".##########.....", "................", "................",
              "................"],
    "dust": ["................", "................", "................", "................", "................",
             ".......##.......", "......#oo#......", ".....#oooo#.....", "....#oo+ooo#....", "...#ooooo+oo#...",
             "..#o+oooooooo#..", ".#oooo+ooo+ooo#.", ".#+++++++++++#..", "..###########...", "................",
             "................"],
    "orb": ["................", "................", ".....######.....", "...##oooooo##...", "..#oo.ooooooo#..",
            "..#o..ooooooo#..", ".#oo.oooooooo+#.", ".#ooooooooooo+#.", ".#ooooooooooo+#.", ".#oooooooooo++#.",
            "..#oooooooo++#..", "..#+ooooo+++#...", "...##++++++##...", ".....######.....", "................",
            "................"],
    "card": ["................", "................", "..############..", "..#oooooooooo#..", "..#o++++++++o#..",
             "..#o+oooooo+o#..", "..#o+o++++o+o#..", "..#o+o+oo+o+o#..", "..#o+o+oo+o+o#..", "..#o+o++++o+o#..",
             "..#o+oooooo+o#..", "..#o++++++++o#..", "..#oooooooooo#..", "..############..", "................",
             "................"],
    "ring": ["................", "................", "....########....", "...#oooooooo#...", "..#oo######oo#..",
             "..#o#......#o#..", "..#o#......#o#..", "..#o#......#o#..", "..#o#......#o#..", "..#o#......#o#..",
             "..#o#......#o#..", "..#+o######o+#..", "...#++++++++#...", "....########....", "................",
             "................"],
    "thread": ["................", ".............##.", "............#o#.", "...........#o#..", "..........#o#...",
               ".....##..#o#....", "....#oo##o#.....", "...#o##oo#......", "...#o#.##.......", "....#o#.........",
               ".....#o#........", "......#o##......", ".......#oo#.....", "........##......", "................",
               "................"],
    "cloth": ["................", "................", "..############..", "..#o+o+o+o+o+#..", "..#+o+o+o+o+o#..",
              "..#o+o+o+o+o+#..", "..#+o+o+o+o+o#..", "..#o+o+o+o+o+#..", "..#+o+o+o+o+o#..", "..#o+o+o+o+o+#..",
              "..#+o+o+o+o+o#..", "..#o+o+o+o+o+#..", "..#+o+o+o+o+o#..", "..############..", "................",
              "................"],
    "tablet": ["................", "...##########...", "...#oooooooo#...", "...#o++++++o#...", "...#o+oooo+o#...",
               "...#o+o++o+o#...", "...#o+o++o+o#...", "...#o+oooo+o#...", "...#o++++++o#...", "...#oooooooo#...",
               "...#o+o+o+oo#...", "...#oooooooo#...", "...#o+o+o+oo#...", "...#oooooooo#...", "...##########...",
               "................"],
    "armor": ["................", ".###......###...", ".#oo#....#oo#...", ".#ooo####ooo#...", ".#oooooooooo#...",
              "..#oooooooo#....", "..#oo++++oo#....", "..#oo+oo+oo#....", "..#oo+oo+oo#....", "..#oo++++oo#....",
              "..#oooooooo#....", "..#oooooooo#....", "..#++++++++#....", "..##########....", "................",
              "................"],
    "watch": ["................", "......####......", "......#++#......", "....########....", "...#oooooooo#...",
              "..#ooo.#.oooo#..", "..#oooo#ooooo#..", "..#oooo#ooooo#..", "..#oooo####oo#..", "..#oooooooooo#..",
              "..#oooooooooo#..", "...#oooooooo#...", "....########....", "................", "................",
              "................"],
    "book": ["................", "..###########...", "..#oooooooo+#...", "..#o++++++o+#...", "..#o+oooo+o+#...",
             "..#o+oooo+o+#...", "..#o++++++o+#...", "..#oooooooo+#...", "..#oooooooo+#...", "..#o++++++o+#...",
             "..#oooooooo+#...", "..#oooooooo+#...", "..###########...", "..#.........#...", "..###########...",
             "................"],
    "hammer": ["................", ".....########...", "....#oooooooo#..", "....#oooooooo#..", "....#oo++++oo#..",
               "....#oooooooo#..", ".....###ss###...", "........ss......", ".......ss.......", "......ss........",
               ".....ss.........", "....ss..........", "...ss...........", "..ss............", ".ss.............",
               "................"],
    "pick": ["................", "...#########....", "..#ooooooooo#...", ".#oo######ooo#..", ".#o#.....ss#oo#.",
             ".##.....ss..#o#.", ".......ss....##.", "......ss........", ".....ss.........", "....ss..........",
             "...ss...........", "..ss............", ".ss.............", "................", "................",
             "................"],
}


def shade(c, f):
    return tuple(max(0, min(255, int(v * f))) for v in c)


def block_texture(style, colour, extra, seed):
    rnd = random.Random(seed)
    im = Image.new("RGBA", (16, 16))
    px = im.load()
    for y in range(16):
        for x in range(16):
            n = 0.92 + rnd.random() * 0.16
            c = shade(colour, n)
            edge = x in (0, 15) or y in (0, 15)
            if style == "ore":
                c = shade((125, 125, 125), n)
            elif style == "plain":
                if edge:
                    c = shade(colour, 0.72)
                elif x in (1, 14) or y in (1, 14):
                    c = shade(colour, 1.12 if (x == 1 or y == 1) else 0.86)
            elif style in ("machine", "duct"):
                if edge:
                    c = shade(colour, 0.55)
                elif x in (1, 14) or y in (1, 14):
                    c = shade(colour, 0.8)
            px[x, y] = c + (255,)
    if style == "ore":
        for _ in range(7):
            x, y = rnd.randrange(1, 14), rnd.randrange(1, 14)
            for dx, dy in ((0, 0), (1, 0), (0, 1)):
                px[x + dx, y + dy] = shade(colour, 0.85 + rnd.random() * 0.25) + (255,)
    if style == "machine":
        acc = extra["accent"]
        for y in range(4, 12):
            for x in range(4, 12):
                px[x, y] = shade(colour, 0.5) + (255,)
        g = GLYPHS[extra["glyph"]]
        for gy, row in enumerate(g):
            for gx, ch in enumerate(row):
                if ch == "#":
                    px[5 + gx + (1 if gx > 2 else 0), 5 + gy + (1 if gy > 2 else 0)] = acc + (255,)
                    px[5 + gx, 5 + gy] = acc + (255,)
    if style == "duct":
        acc = extra["accent"]
        for y in range(5, 11):
            for x in range(5, 11):
                px[x, y] = (acc if 6 <= x <= 9 and 6 <= y <= 9 else shade(acc, 0.6)) + (255,)
    return im


def item_texture(style, colour):
    im = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = im.load()
    stick = (110, 80, 45)
    for y, row in enumerate(SHAPES[style]):
        for x, ch in enumerate(row):
            if ch == "#":
                px[x, y] = shade(colour, 0.4) + (255,)
            elif ch == "o":
                px[x, y] = shade(colour, 1.0 if (x + y) % 5 else 1.15) + (255,)
            elif ch == "+":
                px[x, y] = shade(colour, 0.7) + (255,)
            elif ch == "s":
                px[x, y] = stick + (255,)
    return im


def arrow_sprite(colour):
    im = Image.new("RGBA", (24, 16), (0, 0, 0, 0))
    for y, row in enumerate(ARROW):
        for x, ch in enumerate(row):
            if ch == "#":
                im.putpixel((x, y), colour + (255,))
    return im


def slot_icon(style):
    """The outline of an item, as the game marks its own empty armour slots."""
    im = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for y, row in enumerate(SHAPES[style]):
        for x, ch in enumerate(row):
            if ch == "#":
                im.putpixel((x, y), (85, 85, 85, 255))
            elif ch == "+":
                im.putpixel((x, y), (120, 120, 120, 255))
    return im


def shaped(result, pattern, key, count=1):
    return {"type": "minecraft:crafting_shaped", "category": "misc", "pattern": pattern,
            "key": {k: (v if ":" in v else f"{NS}:{v}") for k, v in key.items()},
            "result": {"id": result if ":" in result else f"{NS}:{result}", "count": count}}


def shapeless(result, items, count=1):
    return {"type": "minecraft:crafting_shapeless", "category": "misc",
            "ingredients": [i if ":" in i else f"{NS}:{i}" for i in items],
            "result": {"id": result if ":" in result else f"{NS}:{result}", "count": count}}


NINE = ["AAA", "AAA", "AAA"]
STONE = "catalyst_stone"
FUEL = "eternal_fuel"
# The mod's own recipes. Each costs in EMC exactly what it makes, so crafting never gains any.
RECIPES = {
    "catalyst_stone": shaped(STONE, ["RGR", "GDG", "RGR"],
                             {"R": "minecraft:redstone", "G": "minecraft:glowstone_dust", "D": "minecraft:diamond"}),
    "catalyst_stone_alt": shaped(STONE, ["GRG", "RDR", "GRG"],
                                 {"R": "minecraft:redstone", "G": "minecraft:glowstone_dust", "D": "minecraft:diamond"}),
    "dense_coal": shapeless("dense_coal", [STONE] + ["minecraft:coal"] * 4),
    "radiant_fuel": shapeless("radiant_fuel", [STONE] + ["dense_coal"] * 4),
    "eternal_fuel": shapeless(FUEL, [STONE] + ["radiant_fuel"] * 4),
    "dark_matter": shaped("dark_matter", ["AAA", "ADA", "AAA"], {"A": FUEL, "D": "minecraft:diamond_block"}),
    "red_matter": shaped("red_matter", ["AAA", "DDD", "AAA"], {"A": FUEL, "D": "dark_matter"}),
    "red_matter_alt": shaped("red_matter", ["ADA", "ADA", "ADA"], {"A": FUEL, "D": "dark_matter"}),
    "dark_matter_block": shaped("dark_matter_block", ["AA", "AA"], {"A": "dark_matter"}),
    "dark_matter_from_block": shapeless("dark_matter", ["dark_matter_block"], 4),
    "red_matter_from_block": shapeless("red_matter", ["red_matter_block"], 4),
    "matter_magenta": shaped("matter_magenta", ["AAA", "RRR", "AAA"], {"A": FUEL, "R": "red_matter"}),
    "matter_magenta_alt": shaped("matter_magenta", ["ARA", "ARA", "ARA"], {"A": FUEL, "R": "red_matter"}),
    "time_watch": shaped("time_watch", ["DGD", "OCO", "DGD"],
                         {"D": "dark_matter", "G": "minecraft:glowstone", "O": "minecraft:obsidian",
                          "C": "minecraft:clock"}),
    "binding_dust_medium": shapeless("binding_dust_medium", ["minecraft:iron_ingot", "minecraft:redstone"], 40),
    "capacitor": shaped("capacitor", [" NP", "NCN", "PN "],
                        {"N": "minecraft:gold_nugget", "P": "charged_dust", "C": "minecraft:copper_ingot"}),
    "infused_cloth": shaped("infused_cloth", ["AA", "AA"], {"A": "infused_thread"}),
    "kit_elite_conversion": shapeless("kit_elite_conversion", ["kit_advanced", "kit_elite"]),
}
for _metal, _block in (("tin_ingot", "tin_block"), ("lead_ingot", "lead_block"), ("silver_ingot", "silver_block"),
                       ("infused_ingot", "infused_block")):
    RECIPES[_block] = shaped(_block, NINE, {"A": _metal})
    RECIPES[f"{_metal}_from_block"] = shapeless(_metal, [_block], 9)


def write(path, obj):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(obj, indent=2) + "\n", encoding="utf-8")


def main():
    assets = ROOT / "assets" / NS
    data = ROOT / "data" / NS
    for d in (assets, data / "horizon", data / "loot_table"):
        if d.exists():
            shutil.rmtree(d)
    lang = {"itemGroup.incremental": "Incremental"}
    tab = []
    for i, (bid, name, style, colour, extra) in enumerate(BLOCKS):
        write(data / "horizon" / "block" / f"{bid}.json", {
            "template": "minecraft:stone",
            "properties": {"hardness": extra.get("hardness", 1.5), "explosion_resistance": 1200.0,
                           "requires_tool": False, "sounds": "minecraft:stone"},
            "item": True})
        write(assets / "blockstates" / f"{bid}.json", {"variants": {"": {"model": f"{NS}:block/{bid}"}}})
        write(assets / "models" / "block" / f"{bid}.json",
              {"parent": "minecraft:block/cube_all", "textures": {"all": f"{NS}:block/{bid}"}})
        write(assets / "models" / "item" / f"{bid}.json", {"parent": f"{NS}:block/{bid}"})
        write(assets / "items" / f"{bid}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/{bid}"}})
        (assets / "textures" / "block").mkdir(parents=True, exist_ok=True)
        block_texture(style, colour, extra, i).save(assets / "textures" / "block" / f"{bid}.png")
        write(data / "loot_table" / "blocks" / f"{bid}.json", {
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": f"{NS}:{bid}"}]}]})
        lang[f"block.{NS}.{bid}"] = name
        tab.append(f"{NS}:{bid}")
    for iid, name, style, colour, extra in ITEMS:
        decl = {"template": extra.get("template", "minecraft:stick")}
        if extra.get("stack"):
            decl["max_stack_size"] = extra["stack"]
        if extra.get("remainder"):
            # A catalyst: recipes use it and leave it in the grid.
            decl["crafting_remainder"] = f"{NS}:{iid}"
        if "template" in extra:
            # The tools never wear out: a room has no way to repair them.
            decl["components"] = {"minecraft:unbreakable": {}}
        write(data / "horizon" / "item" / f"{iid}.json", decl)
        parent = "minecraft:item/handheld" if style in ("hammer", "pick") else "minecraft:item/generated"
        write(assets / "models" / "item" / f"{iid}.json", {"parent": parent, "textures": {"layer0": f"{NS}:item/{iid}"}})
        write(assets / "items" / f"{iid}.json", {"model": {"type": "minecraft:model", "model": f"{NS}:item/{iid}"}})
        (assets / "textures" / "item").mkdir(parents=True, exist_ok=True)
        item_texture(style, colour).save(assets / "textures" / "item" / f"{iid}.png")
        lang[f"item.{NS}.{iid}"] = name
        tab.append(f"{NS}:{iid}")
    write(data / "horizon" / "creative_tab" / "incremental.json",
          {"title": "Incremental", "icon": f"{NS}:stone_table", "items": tab})
    write(ROOT / "data" / "minecraft" / "tags" / "block" / "mineable" / "pickaxe.json",
          {"replace": False, "values": [f"{NS}:{b[0]}" for b in BLOCKS]})
    for name, menu in MENUS.items():
        write(data / "horizon" / "menu" / f"{name}.json", menu)
    sprites = assets / "textures" / "gui" / "sprites"
    sprites.mkdir(parents=True, exist_ok=True)
    arrow_sprite((139, 139, 139)).save(sprites / "arrow_empty.png")
    arrow_sprite((255, 255, 255)).save(sprites / "arrow_full.png")
    for name, style in SLOT_ICONS.items():
        slot_icon(style).save(sprites / f"{name}.png")
    write(assets / "lang" / "en_us.json", lang)
    recipes = data / "recipe"
    if recipes.exists():
        shutil.rmtree(recipes)
    for name, recipe in RECIPES.items():
        write(recipes / f"{name}.json", recipe)
    print(f"{len(BLOCKS)} blocks, {len(ITEMS)} items, {len(MENUS)} menus")


if __name__ == "__main__":
    main()
