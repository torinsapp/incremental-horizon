//! The machines that work items: the furnace, the crusher and the alloy smelter, with their slots,
//! their power and their screens.
//!
//! Items lie in real slots, so the menu, a hopper and the ducts all reach the same ones. The rest
//! of a machine is in its saved compound: `energy`; `Lvl`, a furnace's tier; `Auto`, whether it
//! hands its output to the block below; `Need` and `Prog`, the energy of the work at hand and how
//! much of it is spent; `Of`, what a furnace smelts; `Make`, what the work of the other two will
//! give; `BallLeft`, the work left in the grinding ball in use; `Seed`, the luck of the next work.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    CanPlaceItemEvent, ClientHost, Compound, DrawContext, Hand, Host, HostTransaction, ItemKey,
    ItemPlace, ItemStack, LevelRandomHost, LevelRef, MenuButtonEvent, MenuContainer, MenuPart,
    MenuSlotRulesEvent, ModContainer, PlayerRef, PreRemoveSideEffectsEvent, Registrar, Screen,
    ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenSlot, ScreenTooltipEvent, ServerHost, Text,
};

use crate::machines::{self, CRUSHER, FURNACE, SMELTER};
use crate::util::{
    bar, fmt, get_i, get_i_or, get_list, get_s, level_in_place, max_stack, offset, set_i, set_list,
    set_s, stack_id, stack_of,
};

pub const MACHINES: [&str; 3] = [FURNACE, CRUSHER, SMELTER];

const CAPACITOR: &str = "incremental:capacitor";
const DENSE_CAPACITOR: &str = "incremental:dense_capacitor";
const AUGMENT: &str = "incremental:ore_augment";
const BALL: &str = "incremental:grinding_ball";

// ---------------------------------------------------------------------------
// Recipes
// ---------------------------------------------------------------------------

const SMELT: &[(&str, &str)] = &[
    ("minecraft:cobblestone", "minecraft:stone"),
    ("minecraft:sand", "minecraft:glass"),
    ("minecraft:iron_ore", "minecraft:iron_ingot"),
    ("minecraft:raw_iron", "minecraft:iron_ingot"),
    ("minecraft:copper_ore", "minecraft:copper_ingot"),
    ("minecraft:raw_copper", "minecraft:copper_ingot"),
    ("minecraft:gold_ore", "minecraft:gold_ingot"),
    ("minecraft:raw_gold", "minecraft:gold_ingot"),
    ("minecraft:redstone_ore", "minecraft:redstone"),
    ("minecraft:coal_ore", "minecraft:coal"),
    ("minecraft:emerald_ore", "minecraft:emerald"),
    ("minecraft:diamond_ore", "minecraft:diamond"),
    ("incremental:tin_ore", "incremental:tin_ingot"),
    ("incremental:silver_ore", "incremental:silver_ingot"),
    ("incremental:iron_dust", "minecraft:iron_ingot"),
    ("incremental:copper_dust", "minecraft:copper_ingot"),
    ("incremental:tin_dust", "incremental:tin_ingot"),
    ("incremental:gold_dust", "minecraft:gold_ingot"),
    ("incremental:silver_dust", "incremental:silver_ingot"),
    ("incremental:lead_dust", "incremental:lead_ingot"),
    ("incremental:nickel_dust", "incremental:nickel_ingot"),
];

/// A furnace gets more out of redstone ore than an alloy smelter does.
const FURNACE_REDSTONE: u32 = 4;
/// What smelting one item costs, and what a furnace asks for a dust.
const SMELT_COST: i32 = 2000;
const DUST_COST: i32 = 1500;
/// The most items one work of an alloy smelter takes.
const SMELT_AT_ONCE: u32 = 3;

/// One thing crushing gives: the item, how many, and the chance of each in a thousand.
pub type Gives = (&'static str, u32, u32);

struct Crush {
    input: &'static str,
    energy: i32,
    /// Whether a grinding ball can give the whole lot a second time, not only better chances.
    again: bool,
    gives: &'static [Gives],
}

const fn crush(input: &'static str, energy: i32, gives: &'static [Gives]) -> Crush {
    Crush { input, energy, again: true, gives }
}

const COBBLE: Gives = ("minecraft:cobblestone", 1, 150);

const CRUSH: &[Crush] = &[
    crush("minecraft:iron_ore", 3600, &[
        ("incremental:iron_dust", 2, 1000),
        ("incremental:tin_dust", 1, 50),
        ("incremental:nickel_dust", 1, 100),
        COBBLE,
    ]),
    crush("minecraft:copper_ore", 3600, &[
        ("incremental:copper_dust", 2, 1000),
        ("incremental:gold_dust", 1, 125),
        COBBLE,
    ]),
    crush("incremental:tin_ore", 3600, &[
        ("incremental:tin_dust", 2, 1000),
        COBBLE,
        ("incremental:iron_dust", 1, 100),
    ]),
    crush("minecraft:gold_ore", 3600, &[
        ("incremental:gold_dust", 2, 1000),
        ("incremental:copper_dust", 1, 200),
        COBBLE,
    ]),
    crush("incremental:silver_ore", 3600, &[
        ("incremental:silver_dust", 2, 1000),
        ("incremental:lead_dust", 1, 100),
        COBBLE,
    ]),
    crush("minecraft:redstone_ore", 3600, &[
        ("minecraft:redstone", 8, 1000),
        ("minecraft:redstone", 1, 200),
        ("incremental:silicon", 1, 800),
        COBBLE,
    ]),
    Crush {
        input: "minecraft:glowstone",
        energy: 2400,
        again: false,
        gives: &[("minecraft:glowstone_dust", 3, 1000), ("minecraft:glowstone_dust", 1, 800)],
    },
    crush("minecraft:cobblestone", 2400, &[
        ("minecraft:gravel", 1, 700),
        ("minecraft:gravel", 1, 300),
        ("minecraft:sand", 1, 100),
        ("minecraft:flint", 1, 50),
    ]),
    crush("minecraft:gravel", 2400, &[
        ("minecraft:sand", 1, 700),
        ("minecraft:sand", 1, 300),
        ("minecraft:flint", 1, 300),
    ]),
];

/// A grinding ball: the chance in a thousand that everything comes out twice, what it does to the
/// chances and to the cost, in percent, and how much work one ball lasts.
const BALL_AGAIN: u32 = 400;
const BALL_CHANCE: u32 = 240;
const BALL_COST: i32 = 70;
const BALL_LIFE: i32 = 75_000;

fn smelted(input: &str) -> Option<&'static str> {
    SMELT.iter().find(|(from, _)| *from == input).map(|(_, to)| *to)
}

fn crushed(input: &str) -> Option<&'static Crush> {
    CRUSH.iter().find(|rule| rule.input == input)
}

/// Everything a crusher takes, and what it gives for it.
pub fn crushing() -> impl Iterator<Item = (&'static str, &'static [Gives])> {
    CRUSH.iter().map(|rule| (rule.input, rule.gives))
}

fn is_ore(item: &str) -> bool {
    item.ends_with("_ore")
}

// ---------------------------------------------------------------------------
// Slots and limits
// ---------------------------------------------------------------------------

struct Slots {
    count: usize,
    inputs: &'static [usize],
    outputs: &'static [usize],
    /// The grinding balls' slot, in a crusher.
    ball: Option<usize>,
    /// A furnace's augment or the capacitor of the others.
    upgrade: usize,
}

fn slots(block: &str) -> Slots {
    match block {
        CRUSHER => Slots { count: 7, inputs: &[0], outputs: &[1, 2, 3, 4], ball: Some(5), upgrade: 6 },
        SMELTER => Slots { count: 5, inputs: &[0, 1, 2], outputs: &[3], ball: None, upgrade: 4 },
        _ => Slots { count: 3, inputs: &[0], outputs: &[1], ball: None, upgrade: 2 },
    }
}

pub fn slot_count(block: &str) -> usize {
    slots(block).count
}

pub fn upgrade_slot(block: &str) -> usize {
    slots(block).upgrade
}

/// What a machine can hold, take in each tick and spend each tick.
pub struct Limits {
    pub capacity: i32,
    pub intake: i32,
    pub power: i32,
}

/// What a furnace of each tier spends, and the most it hands over at once.
const TIER_POWER: [i32; 5] = [20, 30, 40, 50, 60];
const TIER_HAND: [u32; 5] = [16, 16, 28, 44, 64];

fn tier(nbt: &Compound) -> usize {
    get_i(nbt, "Lvl").clamp(0, 4) as usize
}

pub fn limits(host: &dyn Host, block: &str, nbt: &Compound, upgrade: Option<&ItemStack>) -> Limits {
    if block == FURNACE {
        let power = TIER_POWER[tier(nbt)];
        return Limits { capacity: power * 1000, intake: power * 4, power };
    }
    // Without a capacitor a machine holds nothing and does nothing.
    let times = match upgrade.map(|stack| stack_id(host, stack)).as_deref() {
        Some(CAPACITOR) => 1,
        Some(DENSE_CAPACITOR) => 5,
        _ => 0,
    };
    Limits { capacity: 100_000 * times, intake: 120 * times, power: 30 * times }
}

/// What a furnace spends in a tick: its full power while its store is nine tenths full, less and
/// less as it runs down.
fn draw_of(energy: i32, power: i32) -> i32 {
    let capacity = power * 1000;
    if energy >= capacity / 10 * 9 {
        power
    } else if energy < capacity / 10 {
        (power / 10).min(energy)
    } else {
        energy / 900
    }
}

// ---------------------------------------------------------------------------
// Items in slots
// ---------------------------------------------------------------------------

type Items = Vec<Option<ItemStack>>;

fn name(host: &dyn Host, items: &[Option<ItemStack>], slot: usize) -> Option<String> {
    items.get(slot)?.as_ref().map(|stack| stack_id(host, stack))
}

/// Put `count` of `item` into `into`, topping up stacks before using an empty slot; answers how
/// many went in.
fn put(host: &dyn Host, items: &mut Items, into: &[usize], item: &str, count: u32) -> u32 {
    let Some(one) = stack_of(host, item, 1) else {
        return 0;
    };
    let most = max_stack(host, item);
    let mut left = count;
    for fresh in [false, true] {
        for slot in into {
            let Some(place) = items.get_mut(*slot) else {
                continue;
            };
            let have = match place {
                Some(stack) if !fresh && stack.is_stackable_with(&one) => stack.count(),
                None if fresh => 0,
                _ => continue,
            };
            let add = left.min(most.saturating_sub(have));
            if add == 0 {
                continue;
            }
            let mut stack = one.clone();
            if stack.set_count(have + add).is_ok() {
                *place = Some(stack);
                left -= add;
            }
        }
    }
    count - left
}

fn take(items: &mut Items, slot: usize, count: u32) {
    if let Some(place) = items.get_mut(slot) {
        *place = place.take().and_then(|stack| stack.shrink(count));
    }
}

/// Offer `count` of `item` to the machine at `pos`; answers how many its input took.
pub fn accept(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str, item: &str, count: u32) -> u32 {
    let Some(entity) = host.block_entity(level, pos) else {
        return 0;
    };
    let slots = slots(block);
    let before: Items = (0..slots.count)
        .map(|slot| entity.item_slot(host, slot as u32).ok().flatten())
        .collect();
    let known = if block == CRUSHER { crushed(item).is_some() } else { smelted(item).is_some() };
    let ores_only = block == FURNACE && before[slots.upgrade].is_some();
    // A machine works one kind of thing at a time.
    let busy = slots
        .inputs
        .iter()
        .any(|slot| name(host, &before, *slot).is_some_and(|other| other != item));
    if !known || busy || (ores_only && !is_ore(item)) {
        return 0;
    }
    let mut after = before.clone();
    let took = put(host, &mut after, slots.inputs, item, count);
    if took == 0 {
        return 0;
    }
    let stored = host.transaction(|host, tx| {
        for slot in slots.inputs {
            if after[*slot] != before[*slot] {
                entity.set_item_slot(host, tx, *slot as u32, after[*slot].clone()).map_err(|_| ())?;
            }
        }
        Ok::<(), ()>(())
    });
    if stored.is_err() {
        return 0;
    }
    let _ = entity.set_changed(host);
    took
}

// ---------------------------------------------------------------------------
// Work
// ---------------------------------------------------------------------------

/// How a machine stands, as its screen tells it.
#[derive(Clone, Copy, PartialEq)]
enum Status {
    Idle,
    Working,
    NoCapacitor,
    NoPower,
    Full,
}

/// A number from 0 to 999 that `seed` and `salt` decide.
fn luck(seed: i32, salt: u64) -> u32 {
    (mix(seed as u32 as u64 ^ salt.wrapping_mul(0x94D0_49BB_1331_11EB)) % 1000) as u32
}

fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A machine during its tick.
struct Work<'a> {
    host: &'a dyn Host,
    block: &'static str,
    items: Items,
    limits: Limits,
    tier: usize,
    energy: i32,
    need: i32,
    done: i32,
    of: String,
    make: Vec<String>,
    ball: i32,
    seed: i32,
    /// Energy spent in this tick.
    used: i32,
    /// How often the output is handed on in this tick.
    hands: i64,
    status: Status,
}

/// The stacks a work under way will give, from its lines of `3 incremental:tin_ingot`.
fn made(lines: &[String]) -> impl Iterator<Item = (u32, &str)> {
    lines.iter().filter_map(|line| {
        let (n, item) = line.split_once(' ')?;
        Some((n.parse().ok()?, item))
    })
}

impl Work<'_> {
    fn stop(&mut self) {
        self.need = 0;
        self.done = 0;
        self.of.clear();
    }

    fn spend(&mut self, energy: i32) {
        self.energy -= energy;
        self.done += energy;
        self.used += energy;
    }

    /// What the furnace can smelt now, into what and how many.
    fn smeltable(&self) -> Option<(String, &'static str, u32)> {
        let item = name(self.host, &self.items, 0)?;
        let ores_only = self.items[2].is_some();
        let made = smelted(&item).filter(|_| !ores_only || is_ore(&item))?;
        let count = if item == "minecraft:redstone_ore" { FURNACE_REDSTONE } else { 1 };
        Some((item, made, count))
    }

    /// Whether the furnace can begin: `Working` if so, else what keeps it.
    fn readiness(&self) -> Status {
        let Some((_, made, count)) = self.smeltable() else {
            return Status::Idle;
        };
        let room = match &self.items[1] {
            None => true,
            Some(stack) => stack_id(self.host, stack) == made && stack.count() + count <= max_stack(self.host, made),
        };
        if !room {
            Status::Full
        } else if self.energy <= 0 {
            Status::NoPower
        } else {
            Status::Working
        }
    }

    fn start_smelting(&mut self) {
        self.stop();
        if self.readiness() != Status::Working {
            return;
        }
        let Some((item, ..)) = self.smeltable() else {
            return;
        };
        let cost = if item.ends_with("_dust") { DUST_COST } else { SMELT_COST };
        // The ore augment asks for half as much again.
        self.need = if self.items[2].is_some() { cost * 3 / 2 } else { cost };
        self.of = item;
    }

    fn smelting_turn(&mut self, time: i64) {
        if self.need == 0 {
            // At rest it looks at its input every four ticks and hands on what is left over.
            if time % 32 == 0 {
                self.hands += 1;
            }
            if time % 4 == 0 {
                self.start_smelting();
            }
            if self.need == 0 {
                return;
            }
        }
        let Some((_, made, count)) = self.smeltable().filter(|(item, ..)| *item == self.of) else {
            // The item was taken or changed: its work is lost.
            self.stop();
            return;
        };
        self.spend(draw_of(self.energy, self.limits.power));
        if self.done >= self.need {
            // What was spent too much comes back.
            let spare = self.done - self.need;
            self.energy = (self.energy + spare).min(self.limits.capacity);
            self.used -= spare;
            // The augment adds half as much again, one at least, as far as there is room.
            let more = if self.items[2].is_some() { (count / 2).max(1) } else { 0 };
            put(self.host, &mut self.items, &[1], made, count + more);
            take(&mut self.items, 0, 1);
            self.hands += 1;
            self.start_smelting();
        } else if self.energy <= 0 {
            // Without power the work is lost, not the item.
            self.stop();
        }
    }

    /// What crushing one of `rule` will give, by the luck of this work.
    fn roll(&self, rule: &Crush, ball: bool) -> Vec<(&'static str, u32)> {
        let mut out = Vec::new();
        let mut salt = 1;
        let rounds = if ball && rule.again && luck(self.seed, 0) < BALL_AGAIN { 2 } else { 1 };
        for _ in 0..rounds {
            for (item, count, chance) in rule.gives {
                let chance = if ball { chance * BALL_CHANCE / 100 } else { *chance };
                let mut n = 0;
                for _ in 0..*count {
                    n += u32::from(luck(self.seed, salt) < chance);
                    salt += 1;
                }
                if n > 0 {
                    out.push((*item, n));
                }
            }
        }
        out
    }

    /// Begin the next work of a crusher or a smelter, if its input, its power and the room for
    /// what will come out allow it. The input is used up now.
    fn start_task(&mut self) {
        let slots = slots(self.block);
        self.status = Status::Idle;
        let Some((first, item)) = slots
            .inputs
            .iter()
            .find_map(|slot| Some((*slot, name(self.host, &self.items, *slot)?)))
        else {
            return;
        };
        let (gives, energy, takes) = if self.block == CRUSHER {
            let Some(rule) = crushed(&item) else {
                return;
            };
            let ball = self.ball > 0;
            let energy = if ball { rule.energy * BALL_COST / 100 } else { rule.energy };
            (self.roll(rule, ball), energy, vec![(first, 1)])
        } else {
            let Some(made) = smelted(&item) else {
                return;
            };
            let mut left = SMELT_AT_ONCE;
            let mut takes = Vec::new();
            for slot in slots.inputs {
                if left == 0 || name(self.host, &self.items, *slot).as_deref() != Some(item.as_str()) {
                    continue;
                }
                let n = self.items[*slot].as_ref().map_or(0, ItemStack::count).min(left);
                takes.push((*slot, n));
                left -= n;
            }
            let n = SMELT_AT_ONCE - left;
            (vec![(made, n)], SMELT_COST * n as i32, takes)
        };
        let mut room = self.items.clone();
        let fits = gives
            .iter()
            .all(|(item, n)| put(self.host, &mut room, slots.outputs, item, *n) == *n);
        if !fits {
            self.status = Status::Full;
            return;
        }
        for (slot, n) in takes {
            take(&mut self.items, slot, n);
        }
        self.make = gives.iter().map(|(item, n)| format!("{n} {item}")).collect();
        self.need = energy;
        self.done = 0;
        self.seed = mix(self.seed as u32 as u64 ^ 0x5DEE_CE66_D1CE_4E5B) as i32;
        self.status = Status::Working;
    }

    fn task_turn(&mut self) {
        if self.limits.power == 0 {
            self.status = Status::NoCapacitor;
            return;
        }
        if self.energy <= 0 {
            self.status = Status::NoPower;
            return;
        }
        if self.need > 0 {
            self.status = Status::Working;
            let spend = self.energy.min(self.limits.power);
            self.spend(spend);
            if let Some(slot) = slots(self.block).ball {
                self.wear_ball(slot, spend);
            }
            if self.done < self.need {
                return;
            }
            for (n, item) in made(&std::mem::take(&mut self.make)) {
                put(self.host, &mut self.items, slots(self.block).outputs, item, n);
            }
            self.stop();
        }
        if self.energy > 0 {
            self.start_task();
        }
    }

    /// A ball wears with every bit of work, and the next one is taken when it is gone. It changes
    /// the works that begin after that.
    fn wear_ball(&mut self, slot: usize, spent: i32) {
        if self.ball > 0 {
            self.ball -= spent;
        }
        if self.ball <= 0 && self.items[slot].is_some() {
            take(&mut self.items, slot, 1);
            self.ball += BALL_LIFE;
        }
        self.ball = self.ball.max(0);
    }
}

/// How much of the menu's numbers there is: energy and capacity in two halves of 15 bits, the
/// progress in a thousand, the status, the energy spent last tick, auto-output, what is left of
/// the grinding ball in a thousand, and the tier.
const NUMBERS: usize = 10;

fn auto(block: &str, nbt: &Compound) -> bool {
    // The room's furnaces hand their output on from the start; the others wait to be told.
    get_i_or(nbt, "Auto", i32::from(block == FURNACE)) != 0
}

fn tick(host: &mut dyn ServerHost, block: &'static str, event: &mut BlockEntityTickEvent<'_>) -> bool {
    let Some(level) = level_in_place(host) else {
        return false;
    };
    let pos = event.pos;
    let time = level.game_time(host).unwrap_or(0);
    let turns = 1 + machines::boost(level, pos, time);
    let slots = slots(block);
    let mut nbt = event.entity.nbt.clone();
    let mut items = event.entity.items.clone();
    items.resize(slots.count, None);
    let limits = limits(host, block, &nbt, items[slots.upgrade].as_ref());

    let mut work = Work {
        host: &*host,
        block,
        items,
        tier: tier(&nbt),
        energy: get_i(&nbt, "energy").clamp(0, limits.capacity),
        limits,
        need: get_i(&nbt, "Need").max(0),
        done: get_i(&nbt, "Prog").max(0),
        of: get_s(&nbt, "Of"),
        make: get_list(&nbt, "Make"),
        ball: get_i(&nbt, "BallLeft").max(0),
        seed: get_i(&nbt, "Seed"),
        used: 0,
        hands: 0,
        status: Status::Idle,
    };
    if block != FURNACE && work.seed == 0 {
        work.seed = mix(time as u64 ^ mix(machines::phase(pos) as u64)) as i32 | 1;
    }
    for _ in 0..turns {
        if block == FURNACE {
            work.smelting_turn(time);
        } else {
            work.task_turn();
        }
    }
    if block == FURNACE {
        work.status = if work.need > 0 { Status::Working } else { work.readiness() };
    } else {
        // Hurried by a watch it uses up all its power every tick, and works all the same.
        if work.used > 0 {
            work.status = Status::Working;
        }
        if machines::due(time, pos, 20) {
            work.hands = turns;
        }
    }
    let Work { mut items, limits, tier, energy, need, done, of, make, ball, seed, used, hands, status, .. } = work;

    // Hand the output to the block below.
    if auto(block, &nbt) {
        let below = offset(pos, [0, -1, 0]);
        let at_once = if block == FURNACE { TIER_HAND[tier] } else { 64 };
        for _ in 0..hands {
            let mut moved = false;
            for slot in slots.outputs {
                let Some(stack) = &items[*slot] else {
                    continue;
                };
                let (item, count) = (stack_id(host, stack), stack.count().min(at_once));
                let took = machines::offer(host, level, pos, below, &item, count);
                if took > 0 {
                    take(&mut items, *slot, took);
                    moved = true;
                    break;
                }
            }
            if !moved {
                break;
            }
        }
    }

    set_i(&mut nbt, "energy", energy);
    set_i(&mut nbt, "Need", need);
    set_i(&mut nbt, "Prog", done);
    if block == FURNACE {
        set_s(&mut nbt, "Of", &of);
    } else {
        set_list(&mut nbt, "Make", &make);
        set_i(&mut nbt, "Seed", seed);
    }
    if block == CRUSHER {
        set_i(&mut nbt, "BallLeft", ball);
    }
    let mut data = vec![0; NUMBERS];
    data[0] = energy & 0x7FFF;
    data[1] = energy >> 15;
    data[2] = limits.capacity & 0x7FFF;
    data[3] = limits.capacity >> 15;
    data[4] = per_mille(done, need);
    data[5] = status as i32;
    data[6] = used.clamp(0, 0x7FFF);
    data[7] = i32::from(auto(block, &nbt));
    data[8] = per_mille(ball, BALL_LIFE);
    data[9] = tier as i32;

    if nbt == event.entity.nbt && items == event.entity.items && data == event.entity.data {
        return false;
    }
    event.entity.nbt = nbt;
    event.entity.items = items;
    event.entity.data = data;
    true
}

fn per_mille(part: i32, whole: i32) -> i32 {
    if whole <= 0 {
        return 0;
    }
    (i64::from(part) * 1000 / i64::from(whole)).clamp(0, 1000) as i32
}

// ---------------------------------------------------------------------------
// Right clicks
// ---------------------------------------------------------------------------

/// Move `count` of the held item into `slot` of the machine at `pos`.
fn fit_from_hand(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], slot: usize, player: u128, count: u32) -> bool {
    let place = ItemPlace::PlayerHand { player, hand: Hand::Main };
    let (Some(resource), Some(entity)) = (place.resource(host), host.block_entity(level, pos)) else {
        return false;
    };
    let there = entity.item_slot(host, slot as u32).ok().flatten();
    let have = there.as_ref().filter(|stack| resource.matches(stack)).map_or(0, ItemStack::count);
    let Some(stack) = resource.to_stack(have + count) else {
        return false;
    };
    let moved = host.transaction(|host, tx| {
        if place.extract(host, tx, &resource, count) != count {
            return Err(());
        }
        entity.set_item_slot(host, tx, slot as u32, Some(stack)).map_err(|_| ())
    });
    if moved.is_ok() {
        let _ = entity.set_changed(host);
    }
    moved.is_ok()
}

/// A right click on the machine at `pos`: fits what is in hand if it is a part for it, else opens
/// its screen. Answers whether the click was used.
pub fn click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    block: &str,
    player: u128,
    held: &str,
    held_n: u32,
) -> bool {
    let (Some(who), Some(entity)) = (host.player(player), host.block_entity(level, pos)) else {
        return false;
    };
    let looks = who.is_spectator(host).unwrap_or(false);
    if !looks && fit(host, level, pos, block, player, who, held, held_n) {
        return true;
    }
    who.open_menu(host, entity).unwrap_or(false)
}

/// Whether a click with `item` fits it to the machine, if there is room for it.
pub fn is_part(block: &str, item: &str) -> bool {
    match block {
        FURNACE => item == AUGMENT || item.starts_with("incremental:kit_"),
        CRUSHER => matches!(item, CAPACITOR | DENSE_CAPACITOR | BALL),
        _ => matches!(item, CAPACITOR | DENSE_CAPACITOR),
    }
}

/// Fit the machine at `pos` with the kit, augment, capacitor or balls in hand; answers whether the
/// item was one of its parts.
#[allow(clippy::too_many_arguments)]
fn fit(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    block: &str,
    player: u128,
    who: PlayerRef,
    held: &str,
    held_n: u32,
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let slots = slots(block);
    let tier = tier(&entity.data(host).unwrap_or_default());
    let fitted = entity.item_slot(host, slots.upgrade as u32).ok().flatten();
    let fitted_id = fitted.as_ref().map(|stack| stack_id(host, stack));
    match (block, held) {
        (FURNACE, "incremental:kit_advanced" | "incremental:kit_elite" | "incremental:kit_elite_conversion") => {
            let to = match held {
                "incremental:kit_advanced" if tier < 3 => 3,
                "incremental:kit_elite" if tier == 3 => 4,
                "incremental:kit_elite_conversion" if tier < 4 => 4,
                _ => {
                    bar(host, who, format!("This kit does not fit a tier {tier} furnace"));
                    return true;
                }
            };
            if machines::take_from_hand(host, player, 1) {
                let mut change = Compound::new();
                set_i(&mut change, "Lvl", to);
                machines::merge(host, level, pos, change);
                bar(host, who, format!("The furnace is tier {to} now"));
            }
            true
        }
        (FURNACE, AUGMENT) if fitted.is_none() => {
            if tier == 0 {
                bar(host, who, "A tier 0 furnace has no room for an augment: fit an upgrade kit first");
            } else if fit_from_hand(host, level, pos, slots.upgrade, player, 1) {
                bar(host, who, "Augment fitted: ores only, two ingots each");
            }
            true
        }
        (CRUSHER | SMELTER, CAPACITOR | DENSE_CAPACITOR) if fitted_id.as_deref() != Some(held) => {
            if fit_from_hand(host, level, pos, slots.upgrade, player, 1) {
                if let Some(old) = fitted {
                    let _ = who.give_stack(host, old);
                }
                bar(host, who, "Capacitor fitted");
            }
            true
        }
        (CRUSHER, BALL) => {
            let Some(slot) = slots.ball else {
                return false;
            };
            let there = entity.item_slot(host, slot as u32).ok().flatten();
            let hand = ItemPlace::PlayerHand { player, hand: Hand::Main }.resource(host);
            // Balls that would not stack with those inside, renamed ones say, stay in the hand.
            if there.as_ref().is_some_and(|stack| hand.is_none_or(|hand| !hand.matches(stack))) {
                return false;
            }
            let have = there.map_or(0, |stack| stack.count());
            let n = max_stack(host, BALL).saturating_sub(have).min(held_n);
            if n == 0 {
                return false;
            }
            if fit_from_hand(host, level, pos, slot, player, n) {
                bar(host, who, "Grinding balls loaded: more output, less work each");
            }
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------

const POWER_BAR: [f32; 4] = [8.0, 18.0, 12.0, 50.0];
const BUTTON: [f32; 4] = [98.0, 57.0, 70.0, 14.0];
const STATUS_AT: [f32; 2] = [26.0, 60.0];
const ARROW_SIZE: [f32; 2] = [24.0, 16.0];

/// Where each slot of a machine lies on its screen, and its arrow.
fn look(block: &str) -> (&'static [[f32; 2]], [f32; 2]) {
    match block {
        CRUSHER => (
            &[
                [32.0, 19.0],
                [86.0, 19.0],
                [104.0, 19.0],
                [86.0, 37.0],
                [104.0, 37.0],
                [32.0, 39.0],
                [152.0, 19.0],
            ],
            [54.0, 19.0],
        ),
        SMELTER => (
            &[[28.0, 29.0], [46.0, 29.0], [64.0, 29.0], [116.0, 29.0], [152.0, 19.0]],
            [85.0, 29.0],
        ),
        _ => (&[[46.0, 29.0], [102.0, 29.0], [152.0, 19.0]], [70.0, 29.0]),
    }
}

fn over(rect: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

/// The menu's numbers as the screen reads them. They are empty until the server's first ones.
struct Numbers<'a>(&'a [i32]);

impl Numbers<'_> {
    fn at(&self, i: usize) -> i32 {
        self.0.get(i).copied().unwrap_or(0)
    }

    fn energy(&self) -> i32 {
        self.at(0) | self.at(1) << 15
    }

    fn capacity(&self) -> i32 {
        self.at(2) | self.at(3) << 15
    }

    fn status(&self) -> String {
        match self.at(5) {
            1 => format!("{} RF/t", self.at(6)),
            2 => "No capacitor".to_owned(),
            3 => "No power".to_owned(),
            4 => "Output full".to_owned(),
            _ => "Idle".to_owned(),
        }
    }
}

fn frame(draw: &mut dyn DrawContext, rect: [f32; 4]) {
    let [x, y, w, h] = rect;
    draw.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xFF37_3737);
    draw.fill([x, y, w + 1.0, h + 1.0], 0xFFFF_FFFF);
    draw.fill(rect, 0xFF26_1414);
}

const LABEL: u32 = 0xFF40_4040;

/// The slots, screen and slot rules of one kind of machine.
#[derive(Clone)]
pub struct WorkPart {
    block: &'static str,
    /// What its input takes, and whether each is an ore.
    takes: Vec<(ItemKey, bool)>,
    upgrades: Vec<ItemKey>,
    ball: ItemKey,
    /// What it can have under way.
    makes: Vec<(&'static str, ItemKey)>,
}

impl WorkPart {
    /// Whether `item` may lie in `slot` beside what `held` says the others hold.
    fn fits(&self, slot: usize, item: ItemKey, held: impl Fn(usize) -> Option<ItemKey>) -> bool {
        let slots = slots(self.block);
        if slot == slots.upgrade {
            return self.upgrades.contains(&item);
        }
        if slots.ball == Some(slot) {
            return item == self.ball;
        }
        let Some((_, ore)) = self.takes.iter().find(|(key, _)| *key == item) else {
            return false;
        };
        let ores_only = self.block == FURNACE && held(slots.upgrade).is_some();
        slots.inputs.contains(&slot)
            && (*ore || !ores_only)
            && slots.inputs.iter().all(|other| *other == slot || held(*other).is_none_or(|key| key == item))
    }
}

#[mod_api::horizon_part]
impl BlockPart for WorkPart {}

#[mod_api::horizon_part]
impl MenuPart for WorkPart {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if !matches!(event.container, MenuContainer::Main) {
            return;
        }
        let context = event.context;
        let item = event.stack.item();
        let mut fits = self.fits(event.slot, item, |slot| {
            context.slot(MenuContainer::Main, slot).map(ItemStack::item)
        });
        if event.slot == slots(self.block).upgrade {
            event.max_stack = 1;
            if self.block == FURNACE {
                // A tier 0 furnace has no room for an augment.
                fits &= context
                    .player
                    .and_then(|player| host.player(player))
                    .and_then(|who| who.level(host))
                    .zip(context.pos)
                    .and_then(|(level, pos)| host.block_entity(level, pos))
                    .and_then(|entity| entity.data(host))
                    .is_some_and(|nbt| tier(&nbt) > 0);
            }
        }
        event.may_place &= fits;
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for WorkPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if !tick(host, self.block, event) {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    /// What a machine has under way comes out when it is broken. The game drops what lies in the
    /// slots.
    fn pre_remove_side_effects(&self, _: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        for (n, item) in made(&get_list(&event.entity.nbt, "Make")) {
            let key = self.makes.iter().find(|(id, _)| *id == item);
            event.drops.extend(key.and_then(|(_, key)| ItemStack::new(*key, n)));
        }
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let items = &event.entity.items;
        Some(self.fits(event.slot as usize, event.stack.item(), |slot| {
            items.get(slot)?.as_ref().map(ItemStack::item)
        }))
    }

    fn menu_button(&self, _: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if event.context.id == 0 {
            let on = auto(self.block, &event.entity.nbt);
            set_i(&mut event.entity.nbt, "Auto", i32::from(!on));
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let slots = slots(self.block);
        let places = look(self.block).0.iter().enumerate().map(|(i, at)| {
            let icon = if i == slots.upgrade {
                Some("incremental:slot_card")
            } else if slots.ball == Some(i) {
                Some("incremental:slot_ball")
            } else {
                None
            };
            Some(ScreenSlot { position: *at, no_item_icon: icon.map(str::to_owned) })
        });
        Some(Screen {
            width: 176.0,
            height: 166.0,
            inventory_x: 8.0,
            inventory_y: 84.0,
            slots: places.collect(),
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let numbers = Numbers(event.data);
        let [x, y] = event.origin;
        let draw = &mut *event.draw;

        let [bx, by, bw, bh] = POWER_BAR;
        frame(draw, [x + bx, y + by, bw, bh]);
        let full = numbers.energy() as f32 / numbers.capacity().max(1) as f32;
        let high = (bh * full.clamp(0.0, 1.0)).round();
        if high > 0.0 {
            draw.fill_gradient([x + bx, y + by + bh - high, bw, high], 0xFFF0_4A30, 0xFF9C_1812);
        }

        let arrow = look(self.block).1;
        let [w, h] = ARROW_SIZE;
        draw.sprite("incremental:arrow_empty", [0.0, 0.0, w, h], [x + arrow[0], y + arrow[1], w, h], None);
        let part = (w * numbers.at(4) as f32 / 1000.0).round();
        if part > 0.0 {
            draw.sprite("incremental:arrow_full", [0.0, 0.0, part, h], [x + arrow[0], y + arrow[1], part, h], None);
        }

        if let Some(slot) = slots(self.block).ball {
            let at = look(self.block).0[slot];
            let left = (16.0 * numbers.at(8) as f32 / 1000.0).ceil();
            frame(draw, [x + at[0] + 20.0, y + at[1], 3.0, 16.0]);
            draw.fill([x + at[0] + 20.0, y + at[1] + 16.0 - left, 3.0, left], 0xFF6F_D45A);
        }

        draw.text(&numbers.status(), [x + STATUS_AT[0], y + STATUS_AT[1]], LABEL, false);
        if self.block == FURNACE {
            let line = format!("Tier {}", numbers.at(9));
            let wide = draw.text_width(&line);
            draw.text(&line, [x + 168.0 - wide, y + 6.0], LABEL, false);
        }

        let cursor = host.cursor();
        let hover = over(BUTTON, [cursor[0] - x, cursor[1] - y]);
        let label = if numbers.at(7) != 0 { "Output: on" } else { "Output: off" };
        let [bx, by, bw, bh] = BUTTON;
        let _ = draw.widget_button([x + bx, y + by, bw, bh], &Text::literal(label.to_owned()), true, hover);
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        over(BUTTON, event.at).then_some(0)
    }

    fn screen_tooltip(&self, _: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let numbers = Numbers(event.data);
        let slots = slots(self.block);
        let (places, arrow) = look(self.block);
        let slot_at = |slot: usize| [places[slot][0], places[slot][1], 16.0, 16.0];
        let mut say = |lines: &[&str]| event.lines.extend(lines.iter().map(|line| (*line).to_owned()));
        if over(POWER_BAR, event.at) {
            let (held, most) = (fmt(numbers.energy() as u128), fmt(numbers.capacity() as u128));
            say(&[&format!("{held} / {most} RF"), "§7Power comes in through energy ducts"]);
        } else if over(BUTTON, event.at) {
            if numbers.at(7) != 0 {
                say(&["§7What it makes goes into the block below", "§7Click to keep it in the machine"]);
            } else {
                say(&["§7What it makes stays in the machine", "§7Click to send it into the block below"]);
            }
        } else if over([arrow[0], arrow[1], ARROW_SIZE[0], ARROW_SIZE[1]], event.at) {
            if numbers.at(5) == 1 {
                say(&[&format!("{}%", numbers.at(4) / 10)]);
            }
        } else if over(slot_at(slots.upgrade), event.at) {
            match (self.block, numbers.at(9)) {
                (FURNACE, 0) => say(&["Augment", "§7Needs an upgrade kit first: click the furnace with one"]),
                (FURNACE, _) => say(&["Augment", "§7An Ore Doubling Augment makes two ingots of each ore"]),
                _ => say(&["Capacitor", "§7The machine runs only with one fitted"]),
            }
        } else if let Some(ball) = slots.ball {
            let [bx, by, ..] = slot_at(ball);
            if over(slot_at(ball), event.at) {
                say(&["Grinding balls", "§7More comes out, for less work"]);
            } else if over([bx + 19.0, by, 5.0, 16.0], event.at) {
                let left = numbers.at(8);
                if left > 0 {
                    say(&[&format!("Ball in use: {}% left", (left / 10).max(1))]);
                } else {
                    say(&["No grinding ball in use"]);
                }
            }
        }
    }
}

/// Declare the machines' block entities, slots, menus and rules.
pub fn register(r: &mut dyn Registrar) {
    for block in MACHINES {
        let slots = slots(block);
        let part = part(r, block);
        let kind = r.block_entity_type(block.trim_start_matches("incremental:")).blocks(&[block]).build();
        let _ = r.block_entity_part(&kind, part.clone());
        let key = r.block_key(block);
        // A machine's menu has its name: `data/incremental/horizon/menu/furnace.json`.
        r.menu_part(block, part);
        let mut inputs = slots.inputs.to_vec();
        inputs.extend(slots.ball);
        let mut reach = inputs.clone();
        reach.extend(slots.outputs);
        r.block_container(
            &key,
            ModContainer {
                slots: slots.count,
                faces: std::array::from_fn(|_| reach.clone()),
                inputs,
                outputs: slots.outputs.to_vec(),
                menu: Some(block.to_owned()),
                facing: None,
            },
        );
    }
}

fn part(r: &mut dyn Registrar, block: &'static str) -> WorkPart {
    let takes: Vec<&str> = if block == CRUSHER {
        CRUSH.iter().map(|rule| rule.input).collect()
    } else {
        SMELT.iter().map(|(from, _)| *from).collect()
    };
    let upgrades: &[&str] = if block == FURNACE { &[AUGMENT] } else { &[CAPACITOR, DENSE_CAPACITOR] };
    let makes: Vec<&'static str> = if block == CRUSHER {
        CRUSH.iter().flat_map(|rule| rule.gives.iter().map(|gives| gives.0)).collect()
    } else {
        SMELT.iter().map(|(_, to)| *to).collect()
    };
    WorkPart {
        block,
        takes: takes.into_iter().map(|item| (r.item_key(item), is_ore(item))).collect(),
        upgrades: upgrades.iter().map(|item| r.item_key(item)).collect(),
        ball: r.item_key(BALL),
        makes: makes.into_iter().map(|item| (item, r.item_key(item))).collect(),
    }
}
