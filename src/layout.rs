//! The room. A pack describes it in `config/incremental/layout.txt`; the mod builds it once per
//! world at a fixed place in the Overworld and puts each new player in it, in adventure mode.
//!
//! The file is line based, positions relative to the room's corner:
//!
//! ```text
//! spawn 8 1 24
//! b 0 0 0 minecraft:white_concrete          a block (any block state string)
//! drawer 4 4 29 minecraft:iron_ore          what an Endless Drawer at that place gives
//! items 4 2 19 0 64 minecraft:cobblestone   a stack in a container's slot
//! items 4 2 19 1 64 a:b {"x:y":1b}          the same with components (SNBT without spaces)
//! int 4 2 29 Lvl 0                          a number in one of the mod's machines
//! ```

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

use mod_api::{
    BlockState, BlockUpdateFlags, Compound, GameMode, HostTransaction, ItemPlace, ItemResource,
    LevelDimension, LevelRef, PlayerRespawnPositionEvent, ServerHost,
};

use crate::util::{block_id, offset, parse_state, set_i, set_s, stack_of, tell};
use crate::{machines, power, state, works};

/// The room's corner in the Overworld: two by two chunks from the origin, above the terrain.
pub const ORIGIN: [i32; 3] = [0, 200, 0];
const OVERWORLD: &str = "minecraft:overworld";

#[derive(Default)]
pub struct Layout {
    pub spawn: [i32; 3],
    pub blocks: Vec<([i32; 3], String)>,
    pub drawers: Vec<([i32; 3], String)>,
    pub items: Vec<([i32; 3], u32, u32, String, Option<String>)>,
    pub ints: Vec<([i32; 3], String, i32)>,
}

static LAYOUT: RwLock<Option<Layout>> = RwLock::new(None);

fn pos(parts: &[&str]) -> Option<[i32; 3]> {
    Some([parts.first()?.parse().ok()?, parts.get(1)?.parse().ok()?, parts.get(2)?.parse().ok()?])
}

pub fn load(config: &Path) {
    let parsed = std::fs::read_to_string(config.join("layout.txt")).ok().map(|text| {
        let mut layout = Layout::default();
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let Some((kind, rest)) = parts.split_first() else {
                continue;
            };
            let Some(at) = pos(rest) else {
                continue;
            };
            let rest = &rest[3..];
            match (*kind, rest) {
                ("spawn", _) => layout.spawn = at,
                ("b", [state]) => layout.blocks.push((at, (*state).to_owned())),
                ("drawer", [item]) => layout.drawers.push((at, (*item).to_owned())),
                ("items", [slot, count, item, components @ ..]) => {
                    if let (Ok(slot), Ok(count)) = (slot.parse(), count.parse()) {
                        let components = components.first().map(|c| (*c).to_owned());
                        layout.items.push((at, slot, count, (*item).to_owned(), components));
                    }
                }
                ("int", [key, value]) => {
                    if let Ok(value) = value.parse() {
                        layout.ints.push((at, (*key).to_owned(), value));
                    }
                }
                _ => {}
            }
        }
        layout
    });
    if let Ok(mut slot) = LAYOUT.write() {
        *slot = parsed.filter(|l| !l.blocks.is_empty());
    }
}

pub fn present() -> bool {
    LAYOUT.read().map(|l| l.is_some()).unwrap_or(false)
}

/// Whether the room's file is from before the machines needed power.
fn unpowered() -> bool {
    let guard = LAYOUT.read();
    guard.ok().as_ref().and_then(|layout| layout.as_ref()).is_some_and(|layout| {
        let has = |block: &str| layout.blocks.iter().any(|(_, state)| state.split('[').next() == Some(block));
        works::MACHINES.iter().any(|machine| has(machine)) && !has(power::CELL)
    })
}

fn spawn_point() -> Option<[f64; 3]> {
    let guard = LAYOUT.read().ok()?;
    let layout = guard.as_ref()?;
    let at = offset(ORIGIN, layout.spawn);
    Some([f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5])
}

/// Build the room if this world does not have it yet. `None` while its chunks are not loaded.
fn ensure_built(host: &mut dyn ServerHost, level: LevelRef) -> Option<bool> {
    let guard = LAYOUT.read().ok()?;
    let layout = guard.as_ref()?;
    let corners = [[0, 0, 0], [31, 0, 0], [0, 0, 31], [31, 0, 31]];
    if !corners.iter().all(|c| level.is_loaded(host, offset(ORIGIN, *c))) {
        return None;
    }
    let (marker_at, marker_state) = layout.blocks.first()?;
    let marker = marker_state.split('[').next().unwrap_or("");
    if state::room_built(host) || block_id(host, level, offset(ORIGIN, *marker_at)) == marker {
        state::note_room(host);
        return Some(false);
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let mut states: HashMap<&str, Option<BlockState>> = HashMap::new();
    for (at, text) in &layout.blocks {
        let state = *states.entry(text.as_str()).or_insert_with(|| parse_state(host, text));
        if let Some(state) = state {
            let _ = level.set_block(host, offset(ORIGIN, *at), state, flags);
        }
    }
    for (at, item) in &layout.drawers {
        let mut change = Compound::new();
        set_s(&mut change, "Item", item);
        machines::merge(host, level, offset(ORIGIN, *at), change);
    }
    for (at, key, value) in &layout.ints {
        let mut change = Compound::new();
        set_i(&mut change, key, *value);
        machines::merge(host, level, offset(ORIGIN, *at), change);
    }
    let mut missing = 0;
    for (at, slot, count, item, components) in &layout.items {
        let stack = match components {
            Some(c) => host.item_from_snbt(&format!("{{id:\"{item}\",count:{count},components:{c}}}")),
            None => stack_of(host, item, *count),
        };
        let Some(stack) = stack else {
            continue;
        };
        // Chests and hoppers are the game's own containers: they fill through their item handler.
        let place = ItemPlace::BlockEntity {
            level,
            pos: offset(ORIGIN, *at),
            side: None,
            slot: *slot as usize,
        };
        let resource = ItemResource::of(&stack);
        let filled = host.transaction(|host, tx| {
            if place.insert(host, tx, &resource, *count) == *count { Ok(()) } else { Err(()) }
        });
        if filled.is_err() {
            missing += 1;
        }
    }
    if missing > 0 {
        eprintln!("incremental: {missing} stacks of the room could not be put in their container");
    }
    state::note_room(host);
    Some(true)
}

/// Put a player who has not been set up into the room. Called every tick until it is done.
pub fn settle(host: &mut dyn ServerHost, player: u128) {
    let Some(spawn) = spawn_point() else {
        return;
    };
    let Some(who) = host.player(player) else {
        return;
    };
    let Some(level) = host.level(OVERWORLD) else {
        return;
    };
    // Hold the player at the spawn point while the chunks load and the room is built.
    let here = who.level(host).is_some_and(|l| l == level);
    if here {
        who.entity().teleport_to(host, spawn, None);
    } else {
        who.entity().teleport_to_level(host, OVERWORLD, spawn, None);
        return;
    }
    let Some(built) = ensure_built(host, level) else {
        return;
    };
    who.entity().teleport_to(host, spawn, None);
    if !state::profile(host, player).is_some_and(|p| p.free) {
        who.set_game_mode(host, GameMode::Adventure);
    }
    if let Some(book) = stack_of(host, "incremental:guide", 1) {
        let _ = who.give_stack(host, book);
    }
    state::update(host, player, |p| p.init = true);
    if built && unpowered() {
        tell(host, who, "This room has machines and no power. Run the pack's importer again, then start a new world.");
    } else if built {
        tell(host, who, "The room is built. Right click with the Room Guide to see what to do.");
    } else {
        tell(host, who, "Welcome to the room. Right click with the Room Guide to see what to do.");
    }
}

/// Where a player who was put in the room comes back after a death, without a bed or an anchor. The
/// world around the room may be empty, so its own spawn point would drop them into the void.
fn home(host: &mut dyn ServerHost, player: u128) -> Option<[f64; 3]> {
    state::profile(host, player).filter(|p| p.init)?;
    spawn_point()
}

pub fn respawn(host: &mut dyn ServerHost, player: u128) {
    let (Some(home), Some(who)) = (home(host, player), host.player(player)) else {
        return;
    };
    if !matches!(who.respawn_config(host), Some(Some(_))) {
        who.entity().teleport_to_level(host, OVERWORLD, home, None);
    }
}

/// The same for a player whose bed or anchor turns out to be gone.
pub fn respawn_without_bed(host: &mut dyn ServerHost, event: &mut PlayerRespawnPositionEvent<'_>) {
    if !event.missing_respawn_block {
        return;
    }
    if let Some(home) = home(host, event.player.uuid()) {
        *event.level = LevelDimension::Overworld;
        *event.position = home;
    }
}
