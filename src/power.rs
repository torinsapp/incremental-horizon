//! Power: the endless cell, the energy ducts and the buffer of a machine.
//!
//! A cell feeds every block its ducts touch, through the game's own energy capability. So another
//! mod's cable can feed the machines here, and these ducts can feed its machines.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    Compound, Direction, ENERGY, EnergyHandler, HostTransaction, InfiniteEnergyHandler, LevelRef,
    Registrar, ServerHost, Transaction,
};

use crate::machines::{self, FURNACE};
use crate::util::{block_id, get_i, offset, set_i};
use crate::works;

pub const CELL: &str = "incremental:energy_cell";
pub const ENERGY_DUCT: &str = "incremental:energy_duct";

/// The most a cell gives in one tick.
pub const CELL_RATE: u32 = 25_000;
/// How often a cell looks at its ducts again.
const LOOK_EVERY: i64 = 20;
/// The most ducts one cell feeds through.
const LONGEST: usize = 512;

/// What a cell's ducts lead to: the blocks that take energy, by the side they are reached from.
struct Line {
    seen: i64,
    ends: Vec<([i32; 3], Direction)>,
}

static LINES: Mutex<Option<HashMap<(LevelRef, [i32; 3]), Line>>> = Mutex::new(None);

/// Forget the lines of the world that was open before.
pub fn forget() {
    if let Ok(mut lines) = LINES.lock() {
        *lines = None;
    }
}

fn follow(host: &mut dyn ServerHost, level: LevelRef, cell: [i32; 3]) -> Vec<([i32; 3], Direction)> {
    let mut ducts = vec![cell];
    let mut ends = Vec::new();
    let mut next = 0;
    while next < ducts.len() {
        let from = ducts[next];
        next += 1;
        for d in Direction::ALL {
            let to = offset(from, d.normal());
            if block_id(host, level, to) == ENERGY_DUCT {
                if !ducts.contains(&to) && ducts.len() < LONGEST {
                    ducts.push(to);
                }
                continue;
            }
            let side = d.opposite();
            if to != cell && !ends.contains(&(to, side)) && level.capability(host, &ENERGY, to, Some(side)).is_some() {
                ends.push((to, side));
            }
        }
    }
    ends
}

/// One tick of a cell: every block on its line gets what it takes.
pub fn cell_tick(host: &mut dyn ServerHost, level: LevelRef, cell: [i32; 3], time: i64) {
    let key = (level, cell);
    let known = LINES.lock().ok().and_then(|lines| {
        let line = lines.as_ref()?.get(&key)?;
        (0..LOOK_EVERY).contains(&(time - line.seen)).then(|| line.ends.clone())
    });
    let ends = known.unwrap_or_else(|| {
        let ends = follow(host, level, cell);
        if let Ok(mut lines) = LINES.lock() {
            let line = Line { seen: time, ends: ends.clone() };
            lines.get_or_insert_with(HashMap::new).insert(key, line);
        }
        ends
    });
    // A watch in reach makes it send again.
    for _ in 0..=machines::boost(level, cell, time) {
        let mut left = CELL_RATE;
        for (at, side) in &ends {
            let Some(to) = level.capability(host, &ENERGY, *at, Some(*side)) else {
                continue;
            };
            let sent = host
                .transaction(|host, tx| Ok::<u32, ()>(to.insert(host, tx, left)))
                .unwrap_or(0);
            left = left.saturating_sub(sent);
            if left == 0 {
                break;
            }
        }
    }
}

/// A machine's buffer as a cable reaches it: it takes energy and gives none back.
struct Buffer {
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
    block: &'static str,
}

impl Buffer {
    fn read(&self, host: &dyn ServerHost) -> Option<(Compound, i32, works::Limits)> {
        let entity = host.block_entity(self.level, self.pos)?;
        let nbt = entity.data(host)?;
        let upgrade = entity.item_slot(host, works::upgrade_slot(self.block) as u32).ok().flatten();
        let limits = works::limits(host, self.block, &nbt, upgrade.as_ref());
        let held = get_i(&nbt, "energy").max(0);
        Some((nbt, held, limits))
    }
}

impl EnergyHandler for Buffer {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.read(host).map_or(0, |(_, held, _)| held as u32)
    }

    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.read(host).map_or(0, |(_, _, limits)| limits.capacity as u32)
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, amount: u32) -> u32 {
        let Some((nbt, held, limits)) = self.read(host) else {
            return 0;
        };
        // A furnace takes its intake each time it is offered power. A crusher and a smelter take
        // theirs once a tick on each side, so they note when they took how much.
        let side = Direction::ALL.iter().position(|d| Some(*d) == self.side).unwrap_or(Direction::ALL.len());
        let (fed_at, fed) = (format!("FedAt{side}"), format!("Fed{side}"));
        let now = self.level.game_time(host).unwrap_or(0) as i32;
        let taken = if get_i(&nbt, &fed_at) == now { get_i(&nbt, &fed) } else { 0 };
        let room = (limits.capacity - held).min(limits.intake - taken).max(0);
        let take = amount.min(room as u32);
        if take == 0 {
            return 0;
        }
        let Some(entity) = host.block_entity(self.level, self.pos) else {
            return 0;
        };
        // Loading the change empties the numbers an open screen shows, so they are put back.
        let shown = entity.data_slots(host);
        let mut change = Compound::new();
        set_i(&mut change, "energy", held + take as i32);
        if self.block != FURNACE {
            set_i(&mut change, &fed_at, now);
            set_i(&mut change, &fed, taken + take as i32);
        }
        if !entity.merge_data_quiet(host, change).unwrap_or(false) {
            return 0;
        }
        if let Some(shown) = shown {
            let _ = entity.set_data_slots(host, shown);
        }
        take
    }

    fn extract(&self, _: &mut dyn ServerHost, _: &Transaction, _: u32) -> u32 {
        0
    }
}

/// Offer the machines' buffers and the cell to every cable in the game.
pub fn register(r: &mut dyn Registrar) {
    for block in works::MACHINES {
        let kind = r.block_entity_type_key(block);
        r.block_entity_capability(&ENERGY, &kind, move |_, _, side, offer| {
            offer.offer(move |_, at| Box::new(Buffer { level: at.level, pos: at.pos, side, block }));
        });
    }
    let cell = r.block_entity_type_key(CELL);
    r.block_entity_capability(&ENERGY, &cell, |_, _, _, offer| {
        offer.offer(|_, _| Box::new(InfiniteEnergyHandler));
    });
}
