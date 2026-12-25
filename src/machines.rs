//! The blocks that move things: endless drawers, ducts with servos, the open crate, the mana pool,
//! the item collector, the pedestal and the EMC generators. The machines that work items are in
//! `works.rs`, the EMC link in `link.rs`.
//!
//! The mod's own blocks hand items to each other directly (`offer`). Anything else is reached
//! through the game's item capability: a drawer shows its item to hoppers and cables that way, a
//! link, a crate and a duct take items from them, and ducts and machines fill a chest or another
//! mod's block with it.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    Compound, Direction, GameMode, Hand, Host, HostTransaction, ITEMS, ItemPlace, ItemResource,
    ItemStack, LevelHost, LevelRef, PlayerRef, Registrar, RemovalReason, ResourceHandler,
    ServerHost, Tag, Transaction,
};

use crate::util::{
    bar, block_id, fmt, get_i, get_s, max_stack, offset, set_i, set_s, stack_id, stack_of, tag, SIDES,
};
use crate::link::{self, LINK};
use crate::power::{self, CELL, ENERGY_DUCT};
use crate::{emc, table, works};

pub const TABLE: &str = "incremental:stone_table";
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
/// The most ducts in one line.
const LONGEST: usize = 512;
/// How far an item can fall into a mana pool, from an open crate above it.
const POOL_DROP: i32 = 3;
/// How many ticks a collector leaves a dropped item to the players, who can pick up what a crate
/// drops after 10 and what they threw after 40. It is less than the time between two deliveries of
/// a servo: those would join on the floor, and what has joined counts as new.
const COLLECT_AFTER: i32 = 50;

/// Pedestals holding a watch: where they stand, to the game time their effect runs out.
static PEDESTALS: Mutex<Option<HashMap<(LevelRef, [i32; 3]), i64>>> = Mutex::new(None);

/// Forget the watches of the world that was open before.
pub fn forget() {
    if let Ok(mut map) = PEDESTALS.lock() {
        *map = None;
    }
}

/// The extra turns the watches in reach give the block at `pos` in this tick.
pub fn boost(level: LevelRef, pos: [i32; 3], now: i64) -> i64 {
    let Ok(map) = PEDESTALS.lock() else {
        return 0;
    };
    let Some(map) = map.as_ref() else {
        return 0;
    };
    let near = map
        .iter()
        .filter(|((there, at), until)| {
            *there == level && **until >= now && (0..3).all(|i| (at[i] - pos[i]).abs() <= WATCH_REACH)
        })
        .count();
    WATCH_BONUS * near as i64
}

/// What a mana pool turns a dropped item into.
const INFUSE: &[(&str, &str)] = &[
    ("minecraft:string", "incremental:infused_thread"),
    ("minecraft:redstone", "incremental:infused_dust"),
    ("minecraft:glowstone_dust", "incremental:infused_dust"),
    ("minecraft:iron_ingot", "incremental:infused_ingot"),
    ("minecraft:iron_block", "incremental:infused_block"),
];

/// Everything a mana pool takes, and what it turns it into.
pub fn infusing() -> impl Iterator<Item = (&'static str, &'static str)> {
    INFUSE.iter().copied()
}

fn is_duct(block: &str) -> bool {
    matches!(block, DUCT | CONDUIT)
}

// ---------------------------------------------------------------------------
// Block entity access
// ---------------------------------------------------------------------------

pub fn data(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Compound> {
    host.block_entity(level, pos)?.data(host)
}

/// Change the saved data of the block entity at `pos`, and send it to the players near it.
pub fn merge(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], change: Compound) -> bool {
    load(host, level, pos, change, true)
}

/// Change what nobody sees from outside.
pub fn merge_quiet(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], change: Compound) -> bool {
    load(host, level, pos, change, false)
}

/// The game loads a change as it loads a saved block: its list of items then ends at the last stack,
/// and its menu's numbers are gone. An open screen counts the slots by that list, so it would show
/// the wrong ones and click them. Both are put back as they were.
fn load(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], change: Compound, tell: bool) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let numbers = entity.data_slots(host).filter(|numbers| !numbers.is_empty());
    let changed = if tell { entity.merge_data(host, change) } else { entity.merge_data_quiet(host, change) };
    if !changed.unwrap_or(false) {
        return false;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return true;
    };
    if let Some(numbers) = numbers {
        let _ = entity.set_data_slots(host, numbers);
    }
    let slots = match block_id(host, level, pos).as_str() {
        LINK => link::SLOTS,
        block if works::MACHINES.contains(&block) => works::slot_count(block),
        _ => return true,
    };
    // The list grows only by a stack in a slot past its end.
    let last = slots as u32 - 1;
    if let (Ok(None), Some(stack)) = (entity.item_slot(host, last), stack_of(host, LINK, 1)) {
        let _ = host.transaction(|host, tx| {
            entity.set_item_slot(host, tx, last, Some(stack))?;
            entity.set_item_slot(host, tx, last, None)
        });
    }
    true
}

fn now(host: &dyn Host, level: LevelRef) -> i64 {
    level.game_time(host).unwrap_or(0)
}

/// A different phase for every position, so blocks on a timer don't all act on one tick.
pub fn phase(pos: [i32; 3]) -> i64 {
    i64::from(pos[0] * 7 + pos[1] * 13 + pos[2] * 29).rem_euclid(1 << 20)
}

pub fn due(time: i64, pos: [i32; 3], every: i64) -> bool {
    (time + phase(pos)).rem_euclid(every) == 0
}

// ---------------------------------------------------------------------------
// Handing items to a block
// ---------------------------------------------------------------------------

/// Offer `count` of `item` from the block at `from` to the one at `pos`; answers how many it took.
pub fn offer(
    host: &mut dyn ServerHost,
    level: LevelRef,
    from: [i32; 3],
    pos: [i32; 3],
    item: &str,
    count: u32,
) -> u32 {
    let block = block_id(host, level, pos);
    match block.as_str() {
        LINK => link::accept(host, level, pos, item, count),
        DUCT | CONDUIT => send(host, level, from, pos, item, count),
        CRATE => crate_drop(host, level, pos, item, count),
        FURNACE | CRUSHER | SMELTER => works::accept(host, level, pos, &block, item, count),
        _ => fill(host, level, pos, item, count),
    }
}

/// Whether a duct can hand items to `block` at `pos`.
fn takes_items(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str) -> bool {
    match block {
        LINK | CRATE | FURNACE | CRUSHER | SMELTER => true,
        DRAWER => false,
        _ => level.capability(host, &ITEMS, pos, Some(Direction::Up)).is_some(),
    }
}

/// Put items into a block that is not the mod's, from above.
fn fill(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &str, count: u32) -> u32 {
    let Some(to) = level.capability(host, &ITEMS, pos, Some(Direction::Up)) else {
        return 0;
    };
    let Some(resource) = stack_of(host, item, 1).map(|stack| ItemResource::of(&stack)) else {
        return 0;
    };
    host.transaction(|host, tx| Ok::<u32, ()>(to.insert_any(host, tx, &resource, count)))
        .unwrap_or(0)
}

/// A drawer as a hopper or a cable reaches it: it never runs out and takes nothing in.
struct Endless {
    level: LevelRef,
    pos: [i32; 3],
}

const ENDLESS: u32 = i32::MAX as u32;

impl ResourceHandler<ItemResource> for Endless {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, _: usize) -> Option<ItemResource> {
        let item = get_s(&data(host, self.level, self.pos)?, "Item");
        stack_of(host, &item, 1).map(|stack| ItemResource::of(&stack))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if self.resource(host, index).is_some() { ENDLESS } else { 0 }
    }

    fn capacity(&self, _: &mut dyn ServerHost, _: usize, _: &ItemResource) -> u32 {
        ENDLESS
    }

    fn is_valid(&self, _: &mut dyn ServerHost, _: usize, _: &ItemResource) -> bool {
        false
    }

    fn insert(&self, _: &mut dyn ServerHost, _: &Transaction, _: usize, _: &ItemResource, _: u32) -> u32 {
        0
    }

    fn extract(&self, host: &mut dyn ServerHost, _: &Transaction, index: usize, what: &ItemResource, amount: u32) -> u32 {
        if self.resource(host, index).as_ref() == Some(what) { amount } else { 0 }
    }
}

/// A link, a crate or a duct as a hopper or a cable reaches it: what it takes is gone at once.
struct Inlet {
    level: LevelRef,
    /// Where the hopper is.
    from: [i32; 3],
    pos: [i32; 3],
    block: &'static str,
}

impl Inlet {
    /// The id of `what`, if it is taken here. A link asks only for a value. The others hand on plain
    /// items: a name or an enchantment would be lost on the way.
    fn takes(&self, host: &dyn ServerHost, what: &ItemResource) -> Option<String> {
        let item = stack_id(host, what.as_stack());
        let good = if self.block == LINK {
            emc::value(&item) > 0
        } else {
            stack_of(host, &item, 1).is_some_and(|plain| ItemResource::of(&plain) == *what)
        };
        good.then_some(item)
    }
}

impl ResourceHandler<ItemResource> for Inlet {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, _: &mut dyn ServerHost, _: usize) -> Option<ItemResource> {
        None
    }

    fn amount(&self, _: &mut dyn ServerHost, _: usize) -> u32 {
        0
    }

    fn capacity(&self, _: &mut dyn ServerHost, _: usize, _: &ItemResource) -> u32 {
        ENDLESS
    }

    fn is_valid(&self, host: &mut dyn ServerHost, _: usize, what: &ItemResource) -> bool {
        self.takes(host, what).is_some()
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, _: usize, what: &ItemResource, amount: u32) -> u32 {
        self.takes(host, what).map_or(0, |item| offer(host, self.level, self.from, self.pos, &item, amount))
    }

    fn extract(&self, _: &mut dyn ServerHost, _: &Transaction, _: usize, _: &ItemResource, _: u32) -> u32 {
        0
    }
}

/// Open the drawers, links, crates and ducts to hoppers and cables.
pub fn register(r: &mut dyn Registrar) {
    let drawer = r.block_entity_type_key(DRAWER);
    r.block_entity_capability(&ITEMS, &drawer, |_, _, _, offer| {
        offer.offer(|_, at| Box::new(Endless { level: at.level, pos: at.pos }));
    });
    for block in [LINK, CRATE, DUCT, CONDUIT] {
        let key = r.block_key(block);
        // Ahead of the slots a link has, which are for its owner's hands.
        r.block_capability_before_game(&ITEMS, &key, move |_, _, _, _, _, offer| {
            offer.offer(move |_, at| {
                let from = at.side.map_or(at.pos, |side| offset(at.pos, side.normal()));
                Box::new(Inlet { level: at.level, from, pos: at.pos, block })
            });
        });
    }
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
        CELL => {
            power::cell_tick(host, level, pos, time);
            false
        }
        POOL => {
            if due(time, pos, 5) {
                pool_tick(host, level, pos);
            }
            false
        }
        COLLECTOR => {
            if get_i(nbt, "Off") == 0 && due(time, pos, 10) {
                collector_tick(host, level, pos);
            }
            false
        }
        PEDESTAL => {
            if get_i(nbt, "Watch") != 0 && due(time, pos, 20) {
                if let Ok(mut map) = PEDESTALS.lock() {
                    map.get_or_insert_with(HashMap::new).insert((level, pos), time + 40);
                }
            }
            false
        }
        EMC_COLLECTOR | FLOWER => {
            if link::owner(nbt).is_none() || !due(time, pos, 20) {
                return false;
            }
            let rate = if block == FLOWER { FLOWER_RATE } else { COLLECTOR_RATE };
            link::keep(nbt, rate * (1 + boost(level, pos, time)) as u128);
            link::pay(host, nbt);
            true
        }
        _ => false,
    }
}

/// How many items a duct moves at once and how often, by what drives it. A watch does not hurry it.
fn duct_rate(block: &str, nbt: &Compound) -> Option<(u32, i64)> {
    if block == CONDUIT {
        return (get_i(nbt, "On") != 0).then_some((4, 11));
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
    let Some((drawer, item)) = SIDES.iter().find_map(|d| {
        let at = offset(pos, *d);
        if block_id(host, level, at) != DRAWER {
            return None;
        }
        let item = get_s(&data(host, level, at)?, "Item");
        (!item.is_empty()).then_some((at, item))
    }) else {
        return;
    };
    send(host, level, drawer, pos, &item, amount);
}

/// Hand items from the block at `from` to whatever takes them along the duct line `pos` belongs to,
/// but never back; answers how many went.
fn send(
    host: &mut dyn ServerHost,
    level: LevelRef,
    from: [i32; 3],
    pos: [i32; 3],
    item: &str,
    count: u32,
) -> u32 {
    let mut seen = vec![pos];
    let mut sinks: Vec<[i32; 3]> = Vec::new();
    let mut next = 0;
    while next < seen.len() {
        let at = seen[next];
        next += 1;
        for d in SIDES {
            let to = offset(at, d);
            let there = block_id(host, level, to);
            if is_duct(&there) {
                if !seen.contains(&to) && seen.len() < LONGEST {
                    seen.push(to);
                }
            } else if to != from && !sinks.contains(&to) && takes_items(host, level, to, &there) {
                sinks.push(to);
            }
        }
    }
    let mut left = count;
    for sink in sinks {
        while left > 0 {
            let took = offer(host, level, pos, sink, item, left);
            if took == 0 {
                break;
            }
            left -= took;
        }
        if left == 0 {
            break;
        }
    }
    count - left
}

/// Whether what is at `at` lies in a mana pool or is falling into one.
fn over_pool(host: &dyn ServerHost, level: LevelRef, at: [f64; 3]) -> bool {
    let [x, y, z] = at.map(|v| v.floor() as i32);
    (0..=POOL_DROP).any(|down| block_id(host, level, [x, y - down, z]) == POOL)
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
    let reach = 5;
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
        if item.age(host).is_some_and(|age| (0..COLLECT_AFTER).contains(&age)) {
            continue;
        }
        let what = stack_id(host, &stack);
        // A broken duct and its servo are to be put back: the room has no others.
        if FITTED.iter().any(|(_, _, _, part)| *part == what) || is_placeable(&stack) {
            continue;
        }
        // What a pool is about to change is left for the pool.
        if INFUSE.iter().any(|(input, _)| *input == what)
            && item.entity().position(host).is_some_and(|at| over_pool(host, level, at))
        {
            continue;
        }
        if link::accept(host, level, link, &what, stack.count()) > 0 {
            let _ = item.entity().remove(host, RemovalReason::Discarded);
        }
    }
}

// ---------------------------------------------------------------------------
// Right clicks
// ---------------------------------------------------------------------------

pub fn take_from_hand(host: &mut dyn ServerHost, player: u128, count: u32) -> bool {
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

/// What a click can fit to a duct or a pedestal: the block, the number that says so, its value and
/// the item.
pub const FITTED: [(&str, &str, i32, &str); 3] = [
    (DUCT, "Servo", 1, "incremental:servo"),
    (DUCT, "Servo", 2, "incremental:fast_servo"),
    (PEDESTAL, "Watch", 1, "incremental:time_watch"),
];

/// Whether a second click on `block` undoes what the first one did, or hides what it said.
pub fn toggles(block: &str) -> bool {
    matches!(block, DUCT | CONDUIT | PEDESTAL | COLLECTOR | FURNACE | CRUSHER | SMELTER)
}

/// Whether a right click on `block` is for the block, and not for what is in hand.
pub fn takes_click(block: &str, held: &str, held_is_block: bool, sneaking: bool) -> bool {
    if !answers(block) || goes_on(held, block) {
        return false;
    }
    let machine = works::MACHINES.contains(&block);
    let part = FITTED.iter().any(|(of, _, _, item)| *of == block && *item == held);
    if held.is_empty() || part || machine && works::is_part(block, held) {
        return true;
    }
    // Sneaking puts what is in hand against the block, as with any block. So does a plain click on
    // a block that only says what it is.
    let has_use = machine || matches!(block, TABLE | LINK | DRAWER | CONDUIT | PEDESTAL | COLLECTOR);
    !sneaking && (has_use || !held_is_block)
}

/// A right click on one of the mod's blocks that `takes_click`, with `held_n` of `held_id` in hand.
/// Answers whether the click was used.
pub fn interact(host: &mut dyn ServerHost, pos: [i32; 3], player: u128, held_id: &str, held_n: u32) -> bool {
    let Some(who) = host.player(player) else {
        return false;
    };
    let Some(level) = who.level(host) else {
        return false;
    };
    let block = block_id(host, level, pos);
    let sneaking = who.is_secondary_use_active(host).unwrap_or(false);
    match block.as_str() {
        TABLE => {
            table::open(host, player);
            true
        }
        LINK => {
            link::click(host, level, pos, who);
            true
        }
        DRAWER => {
            let item = get_s(&data(host, level, pos).unwrap_or_default(), "Item");
            let mode = who.game_mode(host);
            if item.is_empty() {
                if held_n > 0 && matches!(mode, Some(GameMode::Creative)) {
                    let mut change = Compound::new();
                    set_s(&mut change, "Item", held_id);
                    merge(host, level, pos, change);
                    bar(host, who, "Endless drawer: it gives this item now");
                } else {
                    bar(host, who, "Endless drawer: there is nothing in this one");
                }
            } else if matches!(mode, Some(GameMode::Adventure)) {
                // A player who may not build gets nothing out by hand: that is the ducts' work.
                bar(host, who, "Endless drawer: hoppers and ducts take from it, hands do not");
            } else {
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
                    bar(host, who, "Servo taken off");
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
            if !SIDES.iter().any(|d| block_id(host, level, offset(pos, *d)) == DRAWER) {
                bar(host, who, "Conduit: click the one that touches the drawer to switch the line on or off");
                return true;
            }
            let on = get_i(&data(host, level, pos).unwrap_or_default(), "On") != 0;
            let mut change = Compound::new();
            set_i(&mut change, "On", i32::from(!on));
            merge(host, level, pos, change);
            bar(host, who, if on { "Conduit: extracting off" } else { "Conduit: extracting on" });
            true
        }
        FURNACE | CRUSHER | SMELTER => works::click(host, level, pos, &block, player, held_id, held_n),
        CELL => {
            bar(host, who, format!("Endless cell: up to {} RF a tick to what its ducts touch", fmt(u128::from(power::CELL_RATE))));
            true
        }
        ENERGY_DUCT => {
            bar(host, who, "Energy duct: carries a cell's power to every machine it touches");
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
                    bar(host, who, "Watch taken off");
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
            let off = get_i(&data(host, level, pos).unwrap_or_default(), "Off") != 0;
            let mut change = Compound::new();
            set_i(&mut change, "Off", i32::from(!off));
            merge(host, level, pos, change);
            bar(host, who, if off {
                "Item collector: on, sends dropped items nearby into the EMC link it touches"
            } else {
                "Item collector: off, leaves dropped items alone"
            });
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

/// Whether a click with `item` on `block` is meant to place it there: collectors go on a link and
/// ducts on a drawer, so the block must not take the click for itself.
fn goes_on(item: &str, block: &str) -> bool {
    matches!((item, block), (COLLECTOR | EMC_COLLECTOR, LINK) | (DUCT, DRAWER))
}

/// What a block keeps when it is broken and placed again: a drawer its item, a furnace its tier.
pub fn keep_data(level: &dyn LevelHost, block: &str, nbt: &Compound, stack: &mut ItemStack) {
    let mut kept = Compound::new();
    set_s(&mut kept, "id", block);
    // The line under its name: some words, and the item's own name after them.
    let mut line = Compound::new();
    let item = get_s(nbt, "Item");
    let tier = get_i(nbt, "Lvl");
    if block == DRAWER && !item.is_empty() {
        set_s(&mut kept, "Item", &item);
        let kind = if level.block_state_id(&item).is_some() { "block" } else { "item" };
        let mut name = Compound::new();
        set_s(&mut name, "translate", &format!("{kind}.{}", item.replace(':', ".")));
        set_s(&mut line, "text", "Gives ");
        line.insert("extra".into(), Tag::List(vec![Tag::Compound(name)]));
    } else if block == FURNACE && tier > 0 {
        set_i(&mut kept, "Lvl", tier);
        set_s(&mut line, "text", &format!("Tier {tier}"));
    } else {
        return;
    }
    let mut patch = Compound::new();
    patch.insert("minecraft:block_entity_data".into(), Tag::Compound(kept));
    patch.insert("minecraft:lore".into(), Tag::List(vec![Tag::Compound(line)]));
    let _ = stack.apply_components(&patch);
}

/// Whether a stack says where a player who may not build can place it.
fn is_placeable(stack: &ItemStack) -> bool {
    stack.components().is_some_and(|own| tag(own.as_nbt(), "minecraft:can_place_on").is_some())
}

/// Let what broke off be put back by a player who may not build: a duct on a drawer, a collector
/// on a link. The loot tables cannot say so, as they don't know the component.
pub fn placeable_drops(host: &dyn Host, drops: &mut [ItemStack]) {
    for stack in drops {
        let item = stack_id(host, stack);
        let block = match item.as_str() {
            DUCT => DRAWER,
            COLLECTOR => LINK,
            _ => continue,
        };
        let text = format!(
            "{{id:\"{item}\",count:{},components:{{\"minecraft:can_place_on\":[{{blocks:\"{block}\"}}]}}}}",
            stack.count()
        );
        if let Some(made) = host.item_from_snbt(&text) {
            *stack = made;
        }
    }
}

/// Whether `block` is one whose right click the mod answers.
fn answers(block: &str) -> bool {
    block.starts_with("incremental:")
        && matches!(
            block,
            TABLE | LINK | DRAWER | DUCT | CONDUIT | FURNACE | CRUSHER | SMELTER | PEDESTAL | POOL
                | COLLECTOR | EMC_COLLECTOR | FLOWER | CELL | ENERGY_DUCT
        )
}

/// The blocks that hold a block entity, and whether each ticks. The machines tick by `works.rs`.
pub const ENTITIES: &[(&str, &str, bool)] = &[
    ("source_drawer", DRAWER, false),
    ("item_duct", DUCT, true),
    ("conduit", CONDUIT, true),
    ("mana_pool", POOL, true),
    ("item_collector", COLLECTOR, true),
    ("pedestal", PEDESTAL, true),
    ("emc_collector", EMC_COLLECTOR, true),
    ("emc_flower", FLOWER, true),
    ("energy_cell", CELL, true),
];
