//! EMC values. The built-in table covers vanilla items the rooms use and the mod's own items; a
//! pack overrides or adds values in `config/incremental/emc.txt`, one `item-id value` per line.
//! An item with no value, or a value of 0, cannot be burned or learned.

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

use crate::vanilla::VANILLA;

const BASE: &[(&str, u128)] = &[
    // Vanilla items ProjectE's own dump does not carry under a 26.3 name.
    ("minecraft:copper_ingot", 128),
    ("minecraft:copper_block", 1152),
    ("minecraft:shears", 512),
    // Metals. Their dusts are worth nothing until smelted.
    ("incremental:tin_ingot", 256),
    ("incremental:tin_block", 2304),
    ("incremental:silver_ingot", 512),
    ("incremental:silver_block", 4608),
    ("incremental:lead_ingot", 512),
    ("incremental:lead_block", 4608),
    ("incremental:nickel_ingot", 1024),
    ("incremental:silicon", 32),
    ("incremental:servo", 316),
    ("incremental:fast_servo", 152_380),
    ("incremental:item_duct", 117),
    ("incremental:ghost_ingot", 152_064),
    ("incremental:infused_thread", 1000),
    ("incremental:infused_dust", 1000),
    ("incremental:infused_ingot", 2000),
    ("incremental:infused_cloth", 4000),
    ("incremental:infused_block", 18_000),
    ("incremental:elder_block", 147_987),
    ("incremental:terra_block", 1_184_868),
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
    ("incremental:stone_table", 8),
    ("incremental:tome", 3_377_733_550_352_128),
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
    let mut map: HashMap<String, u128> = VANILLA
        .iter()
        .chain(BASE)
        .map(|(k, v)| ((*k).to_owned(), *v))
        .collect();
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
/// Everything that has a value, by name.
pub fn all() -> Vec<String> {
    let mut ids: Vec<String> = VALUES
        .read()
        .ok()
        .and_then(|map| Some(map.as_ref()?.iter().filter(|(_, v)| **v > 0).map(|(id, _)| id.clone()).collect()))
        .unwrap_or_default();
    ids.sort();
    ids
}

pub fn value(id: &str) -> u128 {
    VALUES
        .read()
        .ok()
        .and_then(|map| map.as_ref().and_then(|m| m.get(id).copied()))
        .unwrap_or(0)
}
