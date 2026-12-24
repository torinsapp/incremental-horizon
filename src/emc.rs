//! EMC values. The built-in table covers vanilla items the rooms use and the mod's own items; a
//! pack overrides or adds values in `config/incremental/emc.txt`, one `item-id value` per line.
//! An item with no value, or a value of 0, cannot be burned or learned.

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

const BASE: &[(&str, u128)] = &[
    ("minecraft:cobblestone", 1),
    ("minecraft:stone", 1),
    ("minecraft:dirt", 1),
    ("minecraft:sand", 1),
    ("minecraft:glass", 1),
    ("minecraft:gravel", 4),
    ("minecraft:stick", 4),
    ("minecraft:string", 12),
    ("minecraft:obsidian", 64),
    ("minecraft:redstone", 64),
    ("minecraft:redstone_block", 576),
    ("minecraft:redstone_ore", 64),
    ("minecraft:coal", 128),
    ("minecraft:coal_ore", 128),
    ("minecraft:coal_block", 1152),
    ("minecraft:copper_ingot", 128),
    ("minecraft:copper_ore", 128),
    ("minecraft:raw_copper", 128),
    ("minecraft:copper_block", 1152),
    ("minecraft:iron_ingot", 256),
    ("minecraft:iron_ore", 256),
    ("minecraft:raw_iron", 256),
    ("minecraft:iron_block", 2304),
    ("minecraft:glowstone_dust", 384),
    ("minecraft:glowstone", 1536),
    ("minecraft:gold_ingot", 2048),
    ("minecraft:gold_ore", 2048),
    ("minecraft:raw_gold", 2048),
    ("minecraft:gold_block", 18432),
    ("minecraft:diamond", 8192),
    ("minecraft:diamond_block", 73728),
    ("minecraft:emerald", 16384),
    ("minecraft:emerald_ore", 16384),
    ("minecraft:emerald_block", 147_456),
    ("incremental:tin_ingot", 256),
    ("incremental:tin_ore", 256),
    ("incremental:tin_block", 2304),
    ("incremental:silver_ingot", 512),
    ("incremental:silver_ore", 512),
    ("incremental:silver_dust", 512),
    ("incremental:silver_block", 4608),
    ("incremental:lead_ingot", 512),
    ("incremental:lead_dust", 512),
    ("incremental:lead_block", 4608),
    ("incremental:gold_dust", 2048),
    ("incremental:silicon", 32),
    ("incremental:charged_dust", 32),
    ("incremental:capacitor", 2240),
    ("incremental:dense_capacitor", 50_000),
    ("incremental:grinding_ball", 256),
    ("incremental:servo", 1281),
    ("incremental:fast_servo", 153_345),
    ("incremental:kit_advanced", 1000),
    ("incremental:kit_elite", 1000),
    ("incremental:kit_elite_conversion", 2000),
    ("incremental:ore_augment", 2000),
    ("incremental:ghost_ingot", 152_064),
    ("incremental:infused_thread", 1000),
    ("incremental:infused_dust", 1000),
    ("incremental:infused_ingot", 2000),
    ("incremental:infused_cloth", 9000),
    ("incremental:infused_block", 18_000),
    ("incremental:elder_block", 149_000),
    ("incremental:terra_block", 1_193_000),
    ("incremental:binding_dust_low", 1),
    ("incremental:binding_dust_medium", 8),
    ("incremental:binding_dust_high", 86),
    ("incremental:time_watch", 150_000),
    ("incremental:dark_matter", 139_264),
    ("incremental:red_matter", 466_944),
    ("incremental:dark_matter_block", 557_056),
    ("incremental:red_matter_block", 1_867_776),
];

/// The matter tiers: each is nine of the one before.
const MATTER: [&str; 12] = [
    "magenta", "pink", "purple", "violet", "blue", "cyan", "green", "lime", "yellow", "orange",
    "white", "fading",
];
const MATTER_BASE: u128 = 25_000;

static VALUES: RwLock<Option<HashMap<String, u128>>> = RwLock::new(None);

/// Build the table again: the built-in values, then the pack's file over them.
pub fn load(config: &Path) {
    let mut map: HashMap<String, u128> = BASE.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
    let mut tier = MATTER_BASE;
    for name in MATTER {
        map.insert(format!("incremental:matter_{name}"), tier);
        tier *= 9;
    }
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
