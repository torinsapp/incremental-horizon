//! The rooms. A pack describes them in `config/incremental/layout.txt`; the mod builds them once for
//! every new player, high above the Overworld, and puts the player in them, in adventure mode.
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
    LevelDimension, LevelRef, PlayerRef, PlayerRespawnPositionEvent, ServerHost,
};

use crate::util::{block_id, offset, parse_state, set_i, set_s, stack_of, tell};
use crate::{machines, power, state, works};

/// The corner of the first room in the Overworld: two by two chunks, above the terrain.
const ORIGIN: [i32; 3] = [0, 200, 0];
/// How far east of the last one the next player's room stands.
const APART: i32 = 1024;
/// How many standing rooms to step over in search of a place for a new one.
const STEPS: i32 = 100;
const OVERWORLD: &str = "minecraft:overworld";

#[derive(Default)]
pub struct Layout {
    pub spawn: [i32; 3],
    pub blocks: Vec<([i32; 3], String)>,
    pub drawers: Vec<([i32; 3], String)>,
    pub items: Vec<([i32; 3], u32, u32, String, Option<String>)>,
    pub ints: Vec<([i32; 3], String, i32)>,
}

impl Layout {
    /// The block a standing room is known by. An empty place is all air, so air says nothing.
    fn marker(&self) -> Option<&([i32; 3], String)> {
        self.blocks.iter().find(|(_, state)| state != "minecraft:air")
    }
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
        *slot = parsed.filter(|layout| layout.marker().is_some());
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

/// Where the player of room number `nth` starts.
fn start(nth: i32) -> Option<[i32; 3]> {
    let guard = LAYOUT.read().ok()?;
    let spawn = guard.as_ref()?.spawn;
    Some(offset(offset(ORIGIN, [nth * APART, 0, 0]), spawn))
}

fn standing(at: [i32; 3]) -> [f64; 3] {
    [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5]
}

fn chunk_of(at: [i32; 3]) -> [i32; 2] {
    [at[0] >> 4, at[2] >> 4]
}

/// Whether the room with its corner at `origin` stands. `None` when the place cannot be loaded now.
fn stands(host: &mut dyn ServerHost, level: LevelRef, layout: &Layout, origin: [i32; 3]) -> Option<bool> {
    let (at, state) = layout.marker()?;
    let at = offset(origin, *at);
    if !level.load_chunk(host, chunk_of(at)) {
        return None;
    }
    Some(block_id(host, level, at) == state.split('[').next().unwrap_or(""))
}

/// Give out the next room and answer where its player starts. The count can be behind the rooms: a
/// world of the first version has none, and one whose game was killed may have saved a room without
/// it. So step over what stands.
fn give_out(host: &mut dyn ServerHost, level: LevelRef) -> Option<[i32; 3]> {
    let guard = LAYOUT.read().ok()?;
    let layout = guard.as_ref()?;
    let first = state::rooms(host);
    for nth in first..first + STEPS {
        let origin = offset(ORIGIN, [nth * APART, 0, 0]);
        if !stands(host, level, layout, origin)? {
            state::set_rooms(host, nth + 1);
            return Some(offset(origin, layout.spawn));
        }
    }
    None
}

/// Build the room whose player starts at `home`. `None` when its chunks cannot be loaded now.
fn build(host: &mut dyn ServerHost, level: LevelRef, home: [i32; 3]) -> Option<()> {
    let guard = LAYOUT.read().ok()?;
    let layout = guard.as_ref()?;
    let origin: [i32; 3] = std::array::from_fn(|i| home[i] - layout.spawn[i]);
    let mut chunks: Vec<[i32; 2]> = layout.blocks.iter().map(|(at, _)| chunk_of(offset(origin, *at))).collect();
    chunks.sort_unstable();
    chunks.dedup();
    if !chunks.iter().all(|chunk| level.load_chunk(host, *chunk)) {
        return None;
    }
    // It stands already if the game stopped after building it and before saving the player.
    if stands(host, level, layout, origin)? {
        return Some(());
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let mut states: HashMap<&str, Option<BlockState>> = HashMap::new();
    for (at, text) in &layout.blocks {
        let state = *states.entry(text.as_str()).or_insert_with(|| parse_state(host, text));
        if let Some(state) = state {
            let _ = level.set_block(host, offset(origin, *at), state, flags);
        }
    }
    for (at, item) in &layout.drawers {
        let mut change = Compound::new();
        set_s(&mut change, "Item", item);
        machines::merge(host, level, offset(origin, *at), change);
    }
    for (at, key, value) in &layout.ints {
        let mut change = Compound::new();
        set_i(&mut change, key, *value);
        machines::merge(host, level, offset(origin, *at), change);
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
            pos: offset(origin, *at),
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
    // The game reports no changed blocks in a chunk that does not tick yet: whoever sees these
    // already gets them again.
    for chunk in chunks {
        if let Some(chunk) = level.chunk_ref(host, chunk) {
            let _ = chunk.resend(host);
        }
    }
    Some(())
}

/// A server lets nobody but its operators use or break anything near the world's spawn, and that
/// starts out below the first room. Move it away: a player appears there for a moment at most.
pub fn clear_spawn(host: &mut dyn ServerHost) {
    let Some(level) = host.level(OVERWORLD).filter(|_| present()) else {
        return;
    };
    if level.respawn_data(host).is_some_and(|spawn| spawn.pos[2].abs() < APART / 2) {
        level.set_respawn_data(host, [ORIGIN[0], ORIGIN[1], -APART], 0.0, 0.0);
    }
}

/// Put a player who has not been set up into a room of their own. Called every tick until it is
/// done.
pub fn settle(host: &mut dyn ServerHost, player: u128) {
    let (Some(profile), Some(who)) = (state::profile(host, player), host.player(player)) else {
        return;
    };
    let Some(level) = host.level(OVERWORLD).filter(|_| present()) else {
        return;
    };
    let away = who.level(host).is_none_or(|l| l != level);
    // While everyone is in the Nether or the End the server keeps the Overworld aside, and nothing
    // can be built or counted there. A player in it brings it back with the next tick.
    if !level.in_place(host) {
        if let Some(first) = start(0).filter(|_| away) {
            who.entity().teleport_to_level(host, OVERWORLD, standing(first), None);
        }
        return;
    }
    let home = match profile.home {
        Some(home) => home,
        None => {
            let Some(home) = give_out(host, level) else {
                return;
            };
            state::update(host, player, |p| p.home = Some(home));
            home
        }
    };
    // First the room, then the player: chunks sent to them any earlier would be empty ones.
    if build(host, level, home).is_none() {
        return;
    }
    if away {
        who.entity().teleport_to_level(host, OVERWORLD, standing(home), None);
        return;
    }
    who.entity().teleport_to(host, standing(home), None);
    who.set_game_mode(host, GameMode::Adventure);
    if let Some(book) = stack_of(host, "incremental:guide", 1) {
        let _ = who.give_stack(host, book);
    }
    state::update(host, player, |p| p.init = true);
    if unpowered() {
        tell(host, who, "This room has machines and no power. Run the pack's importer again, then start a new world.");
    } else {
        tell(host, who, "The room is built. Right click with the Room Guide to see what to do.");
    }
}

/// A player joined the world. A world shared with friends puts everyone who joins in its own game
/// mode, but whoever is still in the rooms belongs in adventure mode, and whoever is out does not.
pub fn joined(host: &mut dyn ServerHost, player: u128) {
    let (Some(profile), Some(who)) = (state::profile(host, player), host.player(player)) else {
        return;
    };
    if !profile.init {
        return;
    }
    // Everyone shared the first room before this was saved.
    if profile.home.is_none() {
        let home = start(0);
        state::update(host, player, |p| p.home = home);
    }
    match (who.game_mode(host), profile.free) {
        (Some(GameMode::Survival), false) => who.set_game_mode(host, GameMode::Adventure),
        (Some(GameMode::Adventure), true) => who.set_game_mode(host, GameMode::Survival),
        _ => false,
    };
}

/// Keep a player who is still in the rooms in adventure mode. The world options put guests, and a
/// host who switches commands off, in the world's own mode, and no hook tells. The host of a world
/// with commands and a server's operators may choose.
pub fn hold(host: &mut dyn ServerHost, who: PlayerRef) {
    let chooses = who.permission_level(host).is_some_and(|level| level > 2);
    if !chooses && matches!(who.game_mode(host), Some(GameMode::Survival)) {
        who.set_game_mode(host, GameMode::Adventure);
    }
}

/// Where a player who was put in a room comes back after a death, without a bed or an anchor. The
/// world around the room may be empty, so its own spawn point would drop them into the void.
fn home(host: &mut dyn ServerHost, player: u128) -> Option<[f64; 3]> {
    let profile = state::profile(host, player).filter(|p| p.init)?;
    profile.home.map(standing)
}

/// Take a player back to their room; false when they have none yet.
pub fn send_home(host: &mut dyn ServerHost, player: u128) -> bool {
    let (Some(home), Some(who)) = (home(host, player), host.player(player)) else {
        return false;
    };
    who.entity().teleport_to_level(host, OVERWORLD, home, None)
}

pub fn respawn(host: &mut dyn ServerHost, player: u128) {
    let has_bed = host.player(player).is_some_and(|who| matches!(who.respawn_config(host), Some(Some(_))));
    if !has_bed {
        send_home(host, player);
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
