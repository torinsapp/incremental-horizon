//! The blocks that move and make things: endless drawers, ducts with servos, the powered
//! furnace, crusher and alloy smelter, the EMC link, the open crate, the mana pool, the item
//! collector, the pedestal and the EMC generators.
//!
//! Every block here is the mod's own, so they hand items to each other directly (`offer`)
//! rather than through item capabilities. A machine keeps one input stack, one output stack and
//! one by-product stack in its saved compound.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    Compound, Hand, Host, HostTransaction, ItemPlace, LevelRef, PlayerRef, RemovalReason,
    ServerHost,
};

use crate::util::{
    bar, block_id, fmt, get_i, get_i_or, get_s, id, max_stack, offset, set_i, set_s, stack_id,
    stack_of, SIDES,
};
use crate::{emc, state, table};

pub const TABLE: &str = "incremental:stone_table";
pub const LINK: &str = "incremental:emc_link";
pub const DRAWER: &str = "incremental:source_drawer";
pub const DUCT: &str = "incremental:item_duct";
pub const CONDUIT: &str = "incremental:conduit";
pub const FURNACE: &str = "incremental:furnace";
pub const CRUSHER: &str = "incremental:crusher";
pub const SMELTER: &str = "incremental:alloy_smelter";
pub const CRATE: &str = "incremental:open_crate";
pub const POOL: &str = "incremental:mana_pool";
pub const COLLECTOR: &str = "incremental:item_collector";
pub const PEDESTAL: &str = "incremental:pedestal";
pub const EMC_COLLECTOR: &str = "incremental:emc_collector";
pub const FLOWER: &str = "incremental:emc_flower";

/// What a fading collector makes each second, and what a final flower makes.
const COLLECTOR_RATE: u128 = 671_088_640;
const FLOWER_RATE: u128 = 48_000_000_000_000;
/// Extra work a pedestal holding a watch gives each machine in reach, per pedestal.
const WATCH_BONUS: i64 = 18;
const WATCH_REACH: i32 = 4;

/// Pedestals holding a watch: position to the game time their effect runs out.
static PEDESTALS: Mutex<Option<HashMap<[i32; 3], i64>>> = Mutex::new(None);

fn boost(pos: [i32; 3], now: i64) -> i64 {
    let Ok(map) = PEDESTALS.lock() else {
        return 0;
    };
    let Some(map) = map.as_ref() else {
        return 0;
    };
    let near = map
        .iter()
        .filter(|(at, until)| {
            **until >= now && (0..3).all(|i| (at[i] - pos[i]).abs() <= WATCH_REACH)
        })
        .count();
    WATCH_BONUS * near as i64
}

// ---------------------------------------------------------------------------
// Recipes
// ---------------------------------------------------------------------------

struct Recipe {
    input: &'static str,
    output: &'static str,
    count: u32,
    /// Chance in percent of one more of the output.
    bonus: u32,
    /// A by-product and its chance in percent.
    extra: Option<(&'static str, u32)>,
    /// What the work costs; a machine spends so much each tick.
    energy: i64,
    /// Whether a grinding ball multiplies the output itself, not only the chances.
    grind: bool,
}

const fn r(input: &'static str, output: &'static str, count: u32) -> Recipe {
    Recipe { input, output, count, bonus: 0, extra: None, energy: 2000, grind: true }
}

const fn mill(
    input: &'static str,
    output: &'static str,
    count: u32,
    bonus: u32,
    extra: Option<(&'static str, u32)>,
    energy: i64,
) -> Recipe {
    Recipe { input, output, count, bonus, extra, energy, grind: true }
}

const SMELT: &[Recipe] = &[
    r("minecraft:cobblestone", "minecraft:stone", 1),
    r("minecraft:sand", "minecraft:glass", 1),
    r("minecraft:iron_ore", "minecraft:iron_ingot", 1),
    r("minecraft:raw_iron", "minecraft:iron_ingot", 1),
    r("minecraft:copper_ore", "minecraft:copper_ingot", 1),
    r("minecraft:raw_copper", "minecraft:copper_ingot", 1),
    r("minecraft:gold_ore", "minecraft:gold_ingot", 1),
    r("minecraft:raw_gold", "minecraft:gold_ingot", 1),
    r("minecraft:redstone_ore", "minecraft:redstone", 1),
    r("minecraft:coal_ore", "minecraft:coal", 1),
    r("minecraft:emerald_ore", "minecraft:emerald", 1),
    r("minecraft:diamond_ore", "minecraft:diamond", 1),
    r("incremental:tin_ore", "incremental:tin_ingot", 1),
    r("incremental:silver_ore", "incremental:silver_ingot", 1),
    r("incremental:iron_dust", "minecraft:iron_ingot", 1),
    r("incremental:copper_dust", "minecraft:copper_ingot", 1),
    r("incremental:tin_dust", "incremental:tin_ingot", 1),
    r("incremental:gold_dust", "minecraft:gold_ingot", 1),
    r("incremental:silver_dust", "incremental:silver_ingot", 1),
    r("incremental:lead_dust", "incremental:lead_ingot", 1),
];

const CRUSH: &[Recipe] = &[
    mill("minecraft:iron_ore", "incremental:iron_dust", 2, 0, Some(("incremental:tin_dust", 5)), 3600),
    mill("minecraft:copper_ore", "incremental:copper_dust", 2, 0, Some(("incremental:gold_dust", 12)), 3600),
    mill("incremental:tin_ore", "incremental:tin_dust", 2, 0, Some(("incremental:iron_dust", 10)), 3600),
    mill("minecraft:gold_ore", "incremental:gold_dust", 2, 0, Some(("incremental:copper_dust", 20)), 3600),
    mill("incremental:silver_ore", "incremental:silver_dust", 2, 0, Some(("incremental:lead_dust", 10)), 3600),
    mill("minecraft:redstone_ore", "minecraft:redstone", 8, 20, Some(("incremental:silicon", 80)), 3600),
    Recipe {
        input: "minecraft:glowstone",
        output: "minecraft:glowstone_dust",
        count: 3,
        bonus: 80,
        extra: None,
        energy: 2400,
        grind: false,
    },
    mill("minecraft:cobblestone", "minecraft:gravel", 1, 0, Some(("minecraft:sand", 10)), 2400),
    mill("minecraft:gravel", "minecraft:sand", 1, 0, Some(("minecraft:flint", 30)), 2400),
];

/// A grinding ball: what it does to the output, to the chances and to the cost, in percent, and
/// how much work one ball lasts.
const BALL_GRIND: u32 = 140;
const BALL_CHANCE: u32 = 240;
const BALL_COST: i64 = 70;
const BALL_LIFE: i32 = 75_000;

/// What a mana pool turns a dropped item into.
const INFUSE: &[(&str, &str)] = &[
    ("minecraft:string", "incremental:infused_thread"),
    ("minecraft:redstone", "incremental:infused_dust"),
    ("minecraft:glowstone_dust", "incremental:infused_dust"),
    ("minecraft:iron_ingot", "incremental:infused_ingot"),
    ("minecraft:iron_block", "incremental:infused_block"),
];

fn recipes(block: &str) -> &'static [Recipe] {
    match block {
        FURNACE | SMELTER => SMELT,
        CRUSHER => CRUSH,
        _ => &[],
    }
}

fn recipe(block: &str, input: &str) -> Option<&'static Recipe> {
    recipes(block).iter().find(|r| r.input == input)
}

/// The rule a machine works `input` by, if it takes it: with the ore augment a furnace takes ores
/// only.
fn accepts(block: &str, nbt: &Compound, input: &str) -> Option<&'static Recipe> {
    let ores_only = block == FURNACE && get_i(nbt, "Aug") != 0;
    recipe(block, input).filter(|_| !ores_only || input.ends_with("_ore"))
}

fn is_machine(block: &str) -> bool {
    matches!(block, FURNACE | CRUSHER | SMELTER)
}

fn is_duct(block: &str) -> bool {
    matches!(block, DUCT | CONDUIT)
}

// ---------------------------------------------------------------------------
// Block entity access
// ---------------------------------------------------------------------------

fn data(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Compound> {
    host.block_entity(level, pos)?.data(host)
}

pub fn merge(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], change: Compound) -> bool {
    host.block_entity(level, pos)
        .is_some_and(|entity| entity.merge_data(host, change).unwrap_or(false))
}

fn now(host: &dyn Host, level: LevelRef) -> i64 {
    level.game_time(host).unwrap_or(0)
}

/// A different phase for every position, so blocks on a timer don't all act on one tick.
fn phase(pos: [i32; 3]) -> i64 {
    i64::from(pos[0] * 7 + pos[1] * 13 + pos[2] * 29).rem_euclid(1 << 20)
}

/// A number from 0 to 99 that differs by tick, place and `salt`.
fn roll(time: i64, pos: [i32; 3], salt: u64) -> u32 {
    let mut x = (time as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (phase(pos) as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ salt.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    x = x.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x ^= x >> 29;
    (x % 100) as u32
}

fn due(time: i64, pos: [i32; 3], every: i64) -> bool {
    (time + phase(pos)).rem_euclid(every) == 0
}

// ---------------------------------------------------------------------------
// Handing items to a block
// ---------------------------------------------------------------------------

/// Offer `count` of `item` to the block at `pos`; answers how many it took.
pub fn offer(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &str, count: u32) -> u32 {
    let block = block_id(host, level, pos);
    match block.as_str() {
        LINK => link_accept(host, level, pos, item, count),
        CRATE => crate_drop(host, level, pos, item, count),
        _ if is_machine(&block) => {
            let Some(nbt) = data(host, level, pos) else {
                return 0;
            };
            if accepts(&block, &nbt, item).is_none() {
                return 0;
            }
            let held = get_s(&nbt, "In");
            let have = get_i(&nbt, "InN").max(0) as u32;
            if have > 0 && held != item {
                return 0;
            }
            let room = 64u32.saturating_sub(have).min(count);
            if room == 0 {
                return 0;
            }
            let mut change = Compound::new();
            set_s(&mut change, "In", item);
            set_i(&mut change, "InN", (have + room) as i32);
            if merge(host, level, pos, change) {
                room
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// The link turns what it is given into its owner's EMC. Nothing is learned this way.
fn link_accept(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &str, count: u32) -> u32 {
    let value = emc::value(item);
    if value == 0 {
        return 0;
    }
    let Some(nbt) = data(host, level, pos) else {
        return 0;
    };
    let Ok(owner) = get_s(&nbt, "Owner").parse::<u128>() else {
        return 0;
    };
    let amount = value * u128::from(count);
    if !state::add_emc(host, owner, amount) {
        // The owner is away: keep it in the link until they are back.
        let stored = get_s(&nbt, "Stored").parse::<u128>().unwrap_or(0);
        let mut change = Compound::new();
        set_s(&mut change, "Stored", &stored.saturating_add(amount).to_string());
        merge(host, level, pos, change);
    }
    count
}

/// An open crate drops what it is given into the space below it.
fn crate_drop(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &str, count: u32) -> u32 {
    let min = [f64::from(pos[0]), f64::from(pos[1] - 3), f64::from(pos[2])];
    let max = [f64::from(pos[0] + 1), f64::from(pos[1]), f64::from(pos[2] + 1)];
    let waiting = level
        .entities_in(host, min, max)
        .map(|list| list.into_iter().filter(|e| host.item_entity(*e).is_some()).count())
        .unwrap_or(0);
    if waiting >= 8 {
        return 0;
    }
    let count = count.min(max_stack(host, item));
    let Some(stack) = stack_of(host, item, count) else {
        return 0;
    };
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) - 0.4, f64::from(pos[2]) + 0.5];
    match level.spawn_item_with_motion(host, at[0], at[1], at[2], stack, [0.0, 0.0, 0.0], 10) {
        Ok(Some(_)) => count,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Ticks
// ---------------------------------------------------------------------------

/// One tick of the block entity of `block` at `pos`; answers whether `nbt` changed.
pub fn tick(host: &mut dyn ServerHost, block: &str, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let Some(level) = crate::util::level_in_place(host) else {
        return false;
    };
    let time = now(host, level);
    match block {
        DUCT | CONDUIT => {
            duct_tick(host, level, block, pos, nbt, time);
            false
        }
        FURNACE | CRUSHER | SMELTER => machine_tick(host, level, block, pos, nbt, time),
        LINK => link_tick(host, pos, nbt, time),
        POOL => {
            if due(time, pos, 5) {
                pool_tick(host, level, pos);
            }
            false
        }
        COLLECTOR => {
            if due(time, pos, 10) {
                collector_tick(host, level, pos);
            }
            false
        }
        PEDESTAL => {
            if get_i(nbt, "Watch") != 0 && due(time, pos, 20) {
                if let Ok(mut map) = PEDESTALS.lock() {
                    map.get_or_insert_with(HashMap::new).insert(pos, time + 40);
                }
            }
            false
        }
        EMC_COLLECTOR | FLOWER => {
            if due(time, pos, 20) {
                if let Ok(owner) = get_s(nbt, "Owner").parse::<u128>() {
                    let amount = if block == FLOWER {
                        FLOWER_RATE
                    } else {
                        COLLECTOR_RATE * (1 + boost(pos, time)) as u128
                    };
                    state::add_emc(host, owner, amount);
                }
            }
            false
        }
        _ => false,
    }
}

fn link_tick(host: &mut dyn ServerHost, pos: [i32; 3], nbt: &mut Compound, time: i64) -> bool {
    if !due(time, pos, 40) {
        return false;
    }
    let stored = get_s(nbt, "Stored").parse::<u128>().unwrap_or(0);
    if stored == 0 {
        return false;
    }
    let Ok(owner) = get_s(nbt, "Owner").parse::<u128>() else {
        return false;
    };
    if state::add_emc(host, owner, stored) {
        set_s(nbt, "Stored", "0");
        return true;
    }
    false
}

/// How many items a duct moves at once and how often, by what drives it.
fn duct_rate(block: &str, nbt: &Compound) -> Option<(u32, i64)> {
    if block == CONDUIT {
        return (get_i(nbt, "On") != 0).then_some((4, 20));
    }
    match get_i(nbt, "Servo") {
        1 => Some((8, 60)),
        2 => Some((64, 10)),
        _ => None,
    }
}

fn duct_tick(host: &mut dyn ServerHost, level: LevelRef, block: &str, pos: [i32; 3], nbt: &Compound, time: i64) {
    let Some((amount, every)) = duct_rate(block, nbt) else {
        return;
    };
    if !due(time, pos, every) {
        return;
    }
    // The drawer this duct draws from.
    let Some(item) = SIDES.iter().find_map(|d| {
        let at = offset(pos, *d);
        if block_id(host, level, at) != DRAWER {
            return None;
        }
        let item = get_s(&data(host, level, at)?, "Item");
        (!item.is_empty()).then_some(item)
    }) else {
        return;
    };
    // Every block the duct network touches that is not a duct or a drawer.
    let mut seen = vec![pos];
    let mut sinks: Vec<[i32; 3]> = Vec::new();
    let mut next = 0;
    while next < seen.len() && seen.len() < 32 {
        let at = seen[next];
        next += 1;
        for d in SIDES {
            let to = offset(at, d);
            let there = block_id(host, level, to);
            if is_duct(&there) {
                if !seen.contains(&to) {
                    seen.push(to);
                }
            } else if there != DRAWER && there.starts_with("incremental:") && !sinks.contains(&to) {
                sinks.push(to);
            }
        }
    }
    let mut left = amount.saturating_mul((1 + boost(pos, time)) as u32).min(640);
    for sink in sinks {
        while left > 0 {
            let took = offer(host, level, sink, &item, left.min(64));
            if took == 0 {
                break;
            }
            left -= took;
        }
        if left == 0 {
            break;
        }
    }
}

/// What a machine spends each tick. A furnace spends more with each tier; a crusher or smelter
/// needs a capacitor to run at all, and the dense one makes it five times as fast.
fn machine_power(block: &str, nbt: &Compound) -> i64 {
    match block {
        FURNACE => [20, 30, 50, 80, 120][get_i(nbt, "Lvl").clamp(0, 4) as usize],
        _ => match get_i(nbt, "Cap") {
            1 => 30,
            2 => 150,
            _ => 0,
        },
    }
}

/// What one item costs in this machine. A furnace's tiers cost a little more each, and its ore
/// augment half as much again; a grinding ball makes crushing cheaper.
fn machine_cost(block: &str, nbt: &Compound, rule: &Recipe, ball: bool) -> i64 {
    match block {
        FURNACE => {
            let tier = [100, 105, 110, 115, 120][get_i(nbt, "Lvl").clamp(0, 4) as usize];
            let ore = if get_i(nbt, "Aug") != 0 { 50 } else { 0 };
            rule.energy * (tier + ore) / 100
        }
        CRUSHER if ball => rule.energy * BALL_COST / 100,
        _ => rule.energy,
    }
}

fn machine_tick(host: &mut dyn ServerHost, level: LevelRef, block: &str, pos: [i32; 3], nbt: &mut Compound, time: i64) -> bool {
    let mut changed = false;
    let input = get_s(nbt, "In");
    let mut have = get_i(nbt, "InN").max(0) as u32;
    let power = machine_power(block, nbt);
    let augmented = block == FURNACE && get_i(nbt, "Aug") != 0;
    let rule = accepts(block, nbt, &input);
    if have > 0 && power > 0 {
        if let Some(rule) = rule {
            let mut balls = get_i(nbt, "Balls").max(0);
            let mut ball_left = get_i(nbt, "BallLeft").max(0);
            let mut progress = i64::from(get_i(nbt, "Prog")) + power * (1 + boost(pos, time));
            let mut out = get_s(nbt, "Out");
            let mut out_n = get_i(nbt, "OutN").max(0) as u32;
            let mut extra_id = get_s(nbt, "Out2");
            let mut extra_n = get_i(nbt, "Out2N").max(0) as u32;
            let mut salt = 0u64;
            loop {
                if block == CRUSHER && ball_left <= 0 && balls > 0 {
                    balls -= 1;
                    ball_left = BALL_LIFE;
                }
                let ball = block == CRUSHER && ball_left > 0;
                let cost = machine_cost(block, nbt, rule, ball);
                if progress < cost || have == 0 {
                    break;
                }
                salt += 3;
                // How many come out: the augment adds half again (at least one), a ball
                // multiplies, and what is left over is a chance of one more.
                let mut made = rule.count;
                let mut chance = rule.bonus;
                if augmented {
                    made += (made / 2).max(1);
                }
                if ball {
                    if rule.grind {
                        let scaled = made * BALL_GRIND;
                        made = scaled / 100;
                        if roll(time, pos, salt) < scaled % 100 {
                            made += 1;
                        }
                    }
                    chance = (chance * BALL_CHANCE / 100).min(100);
                }
                if roll(time, pos, salt + 1) < chance {
                    made += 1;
                }
                if out_n > 0 && (out != rule.output || out_n + made > 64) {
                    progress = cost;
                    break;
                }
                out = rule.output.to_owned();
                out_n += made;
                have -= 1;
                progress -= cost;
                if ball {
                    ball_left -= cost.min(i64::from(ball_left)) as i32;
                }
                if let Some((extra, chance)) = rule.extra {
                    let chance = if ball { (chance * BALL_CHANCE / 100).min(100) } else { chance };
                    if roll(time, pos, salt + 2) < chance && (extra_n == 0 || (extra_id == extra && extra_n < 64)) {
                        extra_id = extra.to_owned();
                        extra_n += 1;
                    }
                }
            }
            if have == 0 {
                progress = 0;
            }
            set_i(nbt, "Prog", progress.min(i64::from(i32::MAX)) as i32);
            set_i(nbt, "InN", have as i32);
            set_s(nbt, "Out", &out);
            set_i(nbt, "OutN", out_n as i32);
            set_s(nbt, "Out2", &extra_id);
            set_i(nbt, "Out2N", extra_n as i32);
            if block == CRUSHER {
                set_i(nbt, "Balls", balls);
                set_i(nbt, "BallLeft", ball_left);
            }
            changed = true;
        }
    }
    // Hand the output to the block below.
    if get_i_or(nbt, "Auto", 1) != 0 {
        let below = offset(pos, [0, -1, 0]);
        for (id_key, n_key) in [("Out", "OutN"), ("Out2", "Out2N")] {
            let n = get_i(nbt, n_key).max(0) as u32;
            if n == 0 {
                continue;
            }
            let item = get_s(nbt, id_key);
            let took = offer(host, level, below, &item, n);
            if took > 0 {
                set_i(nbt, n_key, (n - took) as i32);
                changed = true;
            }
        }
    }
    changed
}

fn pool_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let min = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
    let max = [f64::from(pos[0] + 1), f64::from(pos[1]) + 1.75, f64::from(pos[2] + 1)];
    let Some(entities) = level.entities_in(host, min, max) else {
        return;
    };
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.stack(host) else {
            continue;
        };
        let from = stack_id(host, &stack);
        let Some((_, to)) = INFUSE.iter().find(|(input, _)| *input == from) else {
            continue;
        };
        if let Some(made) = stack_of(host, to, stack.count()) {
            let _ = item.set_stack(host, made);
        }
    }
}

fn collector_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(link) = SIDES
        .iter()
        .map(|d| offset(pos, *d))
        .find(|at| block_id(host, level, *at) == LINK)
    else {
        return;
    };
    let reach = 3;
    let min = [f64::from(pos[0] - reach), f64::from(pos[1] - reach), f64::from(pos[2] - reach)];
    let max = [f64::from(pos[0] + reach + 1), f64::from(pos[1] + reach + 1), f64::from(pos[2] + reach + 1)];
    let Some(entities) = level.entities_in(host, min, max) else {
        return;
    };
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.stack(host) else {
            continue;
        };
        let what = stack_id(host, &stack);
        // What a pool can still change is left for the pool.
        if INFUSE.iter().any(|(input, _)| *input == what) {
            continue;
        }
        if link_accept(host, level, link, &what, stack.count()) > 0 {
            let _ = item.entity().remove(host, RemovalReason::Discarded);
        }
    }
}

// ---------------------------------------------------------------------------
// Right clicks
// ---------------------------------------------------------------------------

fn take_from_hand(host: &mut dyn ServerHost, player: u128, count: u32) -> bool {
    let place = ItemPlace::PlayerHand { player, hand: Hand::Main };
    let Some(resource) = place.resource(host) else {
        return false;
    };
    host.transaction(|host, tx| {
        if place.extract(host, tx, &resource, count) == count {
            Ok(())
        } else {
            Err(())
        }
    })
    .is_ok()
}

fn give(host: &mut dyn ServerHost, who: PlayerRef, item: &str, count: u32) -> bool {
    stack_of(host, item, count).is_some_and(|stack| who.give_stack(host, stack).is_ok())
}

/// Drop the servo of the duct at `pos`, which a player is breaking.
pub fn drop_servo(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(level) = host.level("minecraft:overworld") else {
        return;
    };
    let item = match data(host, level, pos).map(|nbt| get_i(&nbt, "Servo")) {
        Some(1) => "incremental:servo",
        Some(2) => "incremental:fast_servo",
        _ => return,
    };
    if let Some(stack) = stack_of(host, item, 1) {
        let _ = level.pop_resource(host, pos, stack);
    }
}

fn machine_status(block: &str, nbt: &Compound) -> String {
    let mut line = String::new();
    let input = get_i(nbt, "InN");
    let output = get_i(nbt, "OutN");
    if input > 0 {
        line.push_str(&format!("In: {input} {}  ", short(&get_s(nbt, "In"))));
    }
    if output > 0 {
        line.push_str(&format!("Out: {output} {}  ", short(&get_s(nbt, "Out"))));
    }
    if get_i(nbt, "Out2N") > 0 {
        line.push_str(&format!("+ {} {}  ", get_i(nbt, "Out2N"), short(&get_s(nbt, "Out2"))));
    }
    if block == FURNACE {
        line.push_str(&format!("Tier {}", get_i(nbt, "Lvl")));
        if get_i(nbt, "Aug") != 0 {
            line.push_str(", ores only, doubled");
        }
    } else {
        line.push_str(match get_i(nbt, "Cap") {
            1 => "Capacitor",
            2 => "Dense capacitor",
            _ => "Needs a capacitor",
        });
        if block == CRUSHER {
            let balls = get_i(nbt, "Balls") + i32::from(get_i(nbt, "BallLeft") > 0);
            if balls > 0 {
                line.push_str(&format!(", {balls} grinding balls"));
            }
        }
    }
    line.push_str(if get_i_or(nbt, "Auto", 1) != 0 { "  Auto-output on" } else { "  Auto-output off" });
    line
}

fn short(item: &str) -> &str {
    item.rsplit(':').next().unwrap_or(item)
}

/// A right click on one of the mod's blocks. Answers whether the click was used.
pub fn interact(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player: u128,
    held: Option<(String, u32)>,
) -> bool {
    let block = block_id(host, level, pos);
    let Some(who) = host.player(player) else {
        return false;
    };
    let sneaking = who.is_secondary_use_active(host).unwrap_or(false);
    let held_id = held.as_ref().map(|(item, _)| item.as_str()).unwrap_or("");
    let held_n = held.as_ref().map(|(_, n)| *n).unwrap_or(0);
    match block.as_str() {
        TABLE => {
            table::open(host, player);
            true
        }
        LINK => {
            let nbt = data(host, level, pos).unwrap_or_default();
            if held_n > 0 && emc::value(held_id) > 0 {
                if take_from_hand(host, player, held_n) {
                    link_accept(host, level, pos, held_id, held_n);
                }
                return true;
            }
            let owner = get_s(&nbt, "Owner").parse::<u128>().ok();
            let line = match owner.and_then(|o| state::profile(host, o).map(|p| p.emc)) {
                Some(amount) => format!("EMC link: {} EMC", fmt(amount)),
                None => "EMC link: its owner is away".to_owned(),
            };
            bar(host, who, line);
            true
        }
        DRAWER => {
            let item = get_s(&data(host, level, pos).unwrap_or_default(), "Item");
            if !item.is_empty() {
                let count = if sneaking { 1 } else { max_stack(host, &item) };
                give(host, who, &item, count);
            }
            true
        }
        DUCT => {
            let nbt = data(host, level, pos).unwrap_or_default();
            let fitted = get_i(&nbt, "Servo");
            let tier = match held_id {
                "incremental:servo" => 1,
                "incremental:fast_servo" => 2,
                _ => 0,
            };
            if tier > fitted && take_from_hand(host, player, 1) {
                if fitted == 1 {
                    give(host, who, "incremental:servo", 1);
                }
                let mut change = Compound::new();
                set_i(&mut change, "Servo", tier);
                merge(host, level, pos, change);
                bar(host, who, if tier == 2 { "High-speed servo fitted" } else { "Servo fitted" });
                return true;
            }
            if held_n == 0 && sneaking && fitted > 0 {
                let mut change = Compound::new();
                set_i(&mut change, "Servo", 0);
                if merge(host, level, pos, change) {
                    give(host, who, if fitted == 2 { "incremental:fast_servo" } else { "incremental:servo" }, 1);
                }
                return true;
            }
            bar(host, who, match fitted {
                1 => "Item duct: servo fitted (sneak-click with an empty hand to take it)",
                2 => "Item duct: high-speed servo fitted",
                _ => "Item duct: click with a servo to pull from the drawer it touches",
            });
            true
        }
        CONDUIT => {
            let on = get_i(&data(host, level, pos).unwrap_or_default(), "On") != 0;
            let mut change = Compound::new();
            set_i(&mut change, "On", i32::from(!on));
            merge(host, level, pos, change);
            bar(host, who, if on { "Conduit: extracting off" } else { "Conduit: extracting on" });
            true
        }
        FURNACE | CRUSHER | SMELTER => {
            machine_click(host, level, &block, pos, player, who, held_id, held_n, sneaking);
            true
        }
        PEDESTAL => {
            let has = get_i(&data(host, level, pos).unwrap_or_default(), "Watch") != 0;
            let mut change = Compound::new();
            if !has && held_id == "incremental:time_watch" && take_from_hand(host, player, 1) {
                set_i(&mut change, "Watch", 1);
                merge(host, level, pos, change);
                bar(host, who, "The watch speeds up machines within 4 blocks");
            } else if has && held_n == 0 {
                set_i(&mut change, "Watch", 0);
                if merge(host, level, pos, change) {
                    give(host, who, "incremental:time_watch", 1);
                }
            } else {
                bar(host, who, if has { "Pedestal: holding a watch" } else { "Pedestal: place a Watch of Hours on it" });
            }
            true
        }
        POOL => {
            bar(host, who, "Mana pool: infuses string, redstone and iron ingots dropped in it");
            true
        }
        COLLECTOR => {
            bar(host, who, "Item collector: sends nearby dropped items into the EMC link it touches");
            true
        }
        EMC_COLLECTOR => {
            bar(host, who, format!("Fading collector: {} EMC a second", fmt(COLLECTOR_RATE)));
            true
        }
        FLOWER => {
            bar(host, who, format!("EMC flower: {} EMC a second", fmt(FLOWER_RATE)));
            true
        }
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn machine_click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    block: &str,
    pos: [i32; 3],
    player: u128,
    who: PlayerRef,
    held_id: &str,
    held_n: u32,
    sneaking: bool,
) {
    let nbt = data(host, level, pos).unwrap_or_default();
    let mut change = Compound::new();
    // Upgrades.
    let upgrade: Option<(&str, i32)> = match (block, held_id) {
        (FURNACE, "incremental:kit_advanced") if get_i(&nbt, "Lvl") < 3 => Some(("Lvl", 3)),
        (FURNACE, "incremental:kit_elite") if get_i(&nbt, "Lvl") == 3 => Some(("Lvl", 4)),
        (FURNACE, "incremental:kit_elite_conversion") if get_i(&nbt, "Lvl") < 4 => Some(("Lvl", 4)),
        (FURNACE, "incremental:ore_augment") if get_i(&nbt, "Aug") == 0 => Some(("Aug", 1)),
        (CRUSHER | SMELTER, "incremental:capacitor") if get_i(&nbt, "Cap") < 1 => Some(("Cap", 1)),
        (CRUSHER | SMELTER, "incremental:dense_capacitor") if get_i(&nbt, "Cap") < 2 => Some(("Cap", 2)),
        _ => None,
    };
    if let Some((key, value)) = upgrade {
        if take_from_hand(host, player, 1) {
            if key == "Cap" && get_i(&nbt, "Cap") == 1 {
                give(host, who, "incremental:capacitor", 1);
            }
            set_i(&mut change, key, value);
            merge(host, level, pos, change);
            bar(host, who, "Upgrade fitted");
        }
        return;
    }
    if block == CRUSHER && held_id == "incremental:grinding_ball" {
        let have = get_i(&nbt, "Balls").max(0) as u32;
        let room = 64u32.saturating_sub(have).min(held_n);
        if room > 0 && take_from_hand(host, player, room) {
            set_i(&mut change, "Balls", (have + room) as i32);
            merge(host, level, pos, change);
            bar(host, who, "Grinding balls loaded: more output, less work each");
        }
        return;
    }
    if held_n > 0 {
        // Put the held stack in.
        if accepts(block, &nbt, held_id).is_none() {
            bar(host, who, "This machine has no use for that");
            return;
        }
        let have = get_i(&nbt, "InN").max(0) as u32;
        if have > 0 && get_s(&nbt, "In") != held_id {
            bar(host, who, "It is busy with something else; take that out first");
            return;
        }
        let room = 64u32.saturating_sub(have).min(held_n);
        if room > 0 && take_from_hand(host, player, room) {
            set_s(&mut change, "In", held_id);
            set_i(&mut change, "InN", (have + room) as i32);
            merge(host, level, pos, change);
        }
        return;
    }
    if sneaking {
        let auto = get_i_or(&nbt, "Auto", 1) != 0;
        set_i(&mut change, "Auto", i32::from(!auto));
        merge(host, level, pos, change);
        bar(host, who, if auto { "Auto-output off: take the output by hand" } else { "Auto-output on" });
        return;
    }
    // An empty hand takes the output, then the by-product, then the input back.
    for (id_key, n_key) in [("Out", "OutN"), ("Out2", "Out2N"), ("In", "InN")] {
        let n = get_i(&nbt, n_key).max(0) as u32;
        if n == 0 {
            continue;
        }
        let item = get_s(&nbt, id_key);
        set_i(&mut change, n_key, 0);
        if merge(host, level, pos, change) {
            give(host, who, &item, n);
        }
        return;
    }
    bar(host, who, machine_status(block, &nbt));
}

/// Whether a click with `item` on `block` is meant to place it there: collectors go on a link and
/// ducts on a drawer, so the block must not take the click for itself.
pub fn goes_on(item: &str, block: &str) -> bool {
    matches!((item, block), (COLLECTOR | EMC_COLLECTOR, LINK) | (DUCT, DRAWER))
}

/// Whether `block` is one whose right click the mod answers.
pub fn answers(block: &str) -> bool {
    block.starts_with("incremental:")
        && matches!(
            block,
            TABLE | LINK | DRAWER | DUCT | CONDUIT | FURNACE | CRUSHER | SMELTER | PEDESTAL | POOL
                | COLLECTOR | EMC_COLLECTOR | FLOWER
        )
}

/// The blocks that hold a block entity, and whether each ticks.
pub const ENTITIES: &[(&str, &str, bool)] = &[
    ("emc_link", LINK, true),
    ("source_drawer", DRAWER, false),
    ("item_duct", DUCT, true),
    ("conduit", CONDUIT, true),
    ("furnace", FURNACE, true),
    ("crusher", CRUSHER, true),
    ("alloy_smelter", SMELTER, true),
    ("mana_pool", POOL, true),
    ("item_collector", COLLECTOR, true),
    ("pedestal", PEDESTAL, true),
    ("emc_collector", EMC_COLLECTOR, true),
    ("emc_flower", FLOWER, true),
];

/// The id helper is used by callers that build ids from short names.
pub fn full(name: &str) -> String {
    id(name)
}
