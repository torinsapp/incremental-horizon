//! EMC values. The built-in table covers vanilla items the rooms use and the mod's own items; a
//! pack overrides or adds values in `config/incremental/emc.txt`, one `item-id value` per line.
//! An item with no value, or a value of 0, cannot be burned or learned.

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

const BASE: &[(&str, u128)] = &[
    // Vanilla. Ores are worth nothing: they have to be smelted first.
    ("minecraft:cobblestone", 1),
    ("minecraft:stone", 1),
    ("minecraft:stone_bricks", 1),
    ("minecraft:dirt", 1),
    ("minecraft:sand", 1),
    ("minecraft:glass", 1),
    ("minecraft:gravel", 4),
    ("minecraft:flint", 4),
    ("minecraft:stick", 4),
    ("minecraft:string", 12),
    ("minecraft:white_wool", 48),
    ("minecraft:charcoal", 32),
    ("minecraft:obsidian", 64),
    ("minecraft:redstone", 64),
    ("minecraft:redstone_block", 576),
    ("minecraft:coal", 128),
    ("minecraft:coal_block", 1152),
    ("minecraft:copper_ingot", 128),
    ("minecraft:copper_block", 1152),
    ("minecraft:iron_nugget", 28),
    ("minecraft:iron_ingot", 256),
    ("minecraft:iron_block", 2304),
    ("minecraft:shears", 512),
    ("minecraft:bucket", 768),
    ("minecraft:compass", 1088),
    ("minecraft:glowstone_dust", 384),
    ("minecraft:glowstone", 1536),
    ("minecraft:gold_nugget", 227),
    ("minecraft:gold_ingot", 2048),
    ("minecraft:gold_block", 18432),
    ("minecraft:clock", 8256),
    ("minecraft:diamond", 8192),
    ("minecraft:diamond_block", 73728),
    ("minecraft:emerald", 16384),
    ("minecraft:emerald_block", 147_456),
    // Metals. Their dusts are worth nothing until smelted.
    ("incremental:tin_ingot", 256),
    ("incremental:tin_block", 2304),
    ("incremental:silver_ingot", 512),
    ("incremental:silver_block", 4608),
    ("incremental:lead_ingot", 512),
    ("incremental:lead_block", 4608),
    ("incremental:silicon", 32),
    // Two iron nuggets, glass, two iron ingots and redstone.
    ("incremental:servo", 633),
    ("incremental:fast_servo", 152_697),
    // Two tin ingots and glass make six.
    ("incremental:item_duct", 85),
    ("incremental:ghost_ingot", 152_064),
    ("incremental:infused_thread", 1000),
    ("incremental:infused_dust", 1000),
    ("incremental:infused_ingot", 2000),
    ("incremental:infused_cloth", 4000),
    ("incremental:infused_block", 18_000),
    ("incremental:elder_block", 148_000),
    ("incremental:terra_block", 1_185_000),
    ("incremental:binding_dust_low", 3),
    ("incremental:binding_dust_medium", 8),
    ("incremental:binding_dust_high", 118),
    ("incremental:sated_chestplate", 512),
    // Four redstone, four glowstone dust and a diamond.
    ("incremental:catalyst_stone", 9984),
    ("incremental:dense_coal", 512),
    ("incremental:radiant_fuel", 2048),
    ("incremental:eternal_fuel", 8192),
    ("incremental:dark_matter", 139_264),
    ("incremental:dark_matter_block", 557_056),
    ("incremental:red_matter", 466_944),
    // Four dark matter, two glowstone, two obsidian and a clock.
    ("incremental:time_watch", 568_512),
];

/// The matter tiers: the first is six eternal fuel and three red matter, each next one is nine
/// of the one before.
const MATTER: [&str; 12] = [
    "magenta", "pink", "purple", "violet", "blue", "cyan", "green", "lime", "yellow", "orange",
    "white", "fading",
];
const MATTER_BASE: u128 = 6 * 8192 + 3 * 466_944;

static VALUES: RwLock<Option<HashMap<String, u128>>> = RwLock::new(None);

/// Build the table again: the built-in values, then the pack's file over them.
pub fn load(config: &Path) {
    let mut map: HashMap<String, u128> = BASE.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
    let mut tier = MATTER_BASE;
    let mut tiers = [0u128; 12];
    for (i, name) in MATTER.iter().enumerate() {
        tiers[i] = tier;
        map.insert(format!("incremental:matter_{name}"), tier);
        tier *= 9;
    }
    // The maul: six fading matter, a red matter and two yellow matter.
    map.insert("incremental:matter_maul".to_owned(), 6 * tiers[11] + 466_944 + 2 * tiers[8]);
    if let Ok(text) = std::fs::read_to_string(config.join("emc.txt")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            if let (Some(id), Some(value)) = (parts.next(), parts.next()) {
                if let Ok(value) = value.parse::<u128>() {
                    map.insert(id.to_owned(), value);
                }
            }
        }
    }
    if let Ok(mut slot) = VALUES.write() {
        *slot = Some(map);
    }
}

/// An item's EMC; 0 when it has none.
pub fn value(id: &str) -> u128 {
    VALUES
        .read()
        .ok()
        .and_then(|map| map.as_ref().and_then(|m| m.get(id).copied()))
        .unwrap_or(0)
}
