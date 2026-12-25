//! Incremental for Horizon: EMC rooms.
//!
//! A player learns items at a transmutation table, buys them back with EMC, and builds lines of
//! endless drawers, ducts and machines that feed a personal EMC link. The mod supplies the
//! blocks, the items and the rules; a pack supplies the room, its recipes and its guide as files
//! in `config/incremental/` (see `layout.rs`, `guide.rs` and `emc.rs`).

mod emc;
mod guide;
mod layout;
mod link;
mod machines;
mod power;
mod state;
mod table;
mod util;
mod vanilla;
mod works;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use mod_api::{
    self, BlockDropsEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent,
    BlockPart, Command, CommandArgumentValue, Compound, DataPackFilesEvent, DatapackSyncEvent, Flow, Hand, Hooks,
    Host, HostSide, InstanceDirectory, InteractionResult, ItemKey, ItemPart, ItemStack,
    LevelHost, LevelRandomHost, LootDropsEvent, MenuClickedEvent, MenuClosedEvent, OnBlockPlacedByEvent,
    PlayerRespawnPositionEvent, PlayerRespawnedEvent, PreRemoveSideEffectsEvent, RegisterCommandsEvent, Registrar,
    RegistrationContext, RightClickBlockEvent, RightClickItemEvent, RunModCommandEvent, ServerHost,
    ServerStartedEvent, ServerTickEvent, ServerTickPhase, Text,
};

use util::{bar_quiet, block_id, fmt, get_i, set_s, stack_id};

/// One of the mod's block entities: it ticks if its block does anything on its own.
struct EntityPart {
    block: &'static str,
    ticks: bool,
    /// What a click can fit to it: the number that says so, its value, and the item.
    fitted: Vec<(&'static str, i32, ItemKey)>,
}

#[mod_api::horizon_part]
impl BlockPart for EntityPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for EntityPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = self.ticks;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if !machines::tick(host, self.block, event.pos, &mut event.entity.nbt) {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    /// A broken duct gives back its servo, a pedestal its watch.
    fn pre_remove_side_effects(&self, _: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let nbt = &event.entity.nbt;
        let fitted = self.fitted.iter().filter(|(key, value, _)| get_i(nbt, key) == *value);
        event.drops.extend(fitted.filter_map(|(_, _, item)| ItemStack::new(*item, 1)));
    }
}

/// What a right click with the main hand opens or uses.
enum Use {
    Table,
    Guide,
    Block,
}

/// Both sides of the game ask this and must come to the same answer: a player's own game that
/// does not know that a click is used goes on with the other hand.
fn use_of(host: &dyn Host, player: u128, pos: [i32; 3], held: &str) -> Option<Use> {
    let who = host.player(player)?;
    let block = block_id(host, who.level(host)?, pos);
    if who.is_spectator(host).unwrap_or(false) {
        // Spectators look into machines and touch nothing.
        return works::MACHINES.contains(&block.as_str()).then_some(Use::Block);
    }
    match held {
        "incremental:pocket_table" => Some(Use::Table),
        "incremental:guide" => Some(Use::Guide),
        _ => {
            let sneaking = who.is_secondary_use_active(host).unwrap_or(false);
            let is_block = host.block_key(held).is_some();
            machines::takes_click(&block, held, is_block, sneaking).then_some(Use::Block)
        }
    }
}

/// A link, a collector and a flower belong to whoever places them.
struct OwnerPart;

#[mod_api::horizon_part]
impl ItemPart for OwnerPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(placer) = event.placer else {
            return;
        };
        let Some(level) = placer.level(host) else {
            return;
        };
        let mut change = Compound::new();
        set_s(&mut change, "Owner", &placer.uuid().to_string());
        machines::merge(host, level, event.pos, change);
    }
}

/// The game folder, noted at registration: the host does not answer `instance_dir` while it
/// loads data, which is when the pack's recipes are wanted.
static HOME: Mutex<Option<PathBuf>> = Mutex::new(None);

fn note_home(cx: &RegistrationContext) {
    let home = match cx.instance_dir() {
        Ok(InstanceDirectory::Windows(units)) => PathBuf::from(String::from_utf16_lossy(units)),
        Ok(InstanceDirectory::Unix(bytes)) => PathBuf::from(String::from_utf8_lossy(bytes).into_owned()),
        _ => return,
    };
    *HOME.lock().unwrap() = Some(home);
}

/// Read the pack's files in `config/incremental` of the game folder; answers that folder.
fn load_config() -> PathBuf {
    let home = HOME.lock().unwrap().clone().unwrap_or_default();
    let config = home.join("config").join("incremental");
    emc::load(&config);
    layout::load(&config);
    guide::load(&config);
    config
}

static TICKS: AtomicU64 = AtomicU64::new(0);
/// Each player's EMC a second ago, for the rate shown over the hotbar.
static LAST_EMC: Mutex<Option<HashMap<u128, u128>>> = Mutex::new(None);

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        note_home(cx);
        for (name, block, ticks) in machines::ENTITIES {
            let kind = r.block_entity_type(name).blocks(&[block]).build();
            let fitted = machines::FITTED.iter().filter(|(of, ..)| of == block);
            let fitted = fitted.map(|(_, key, value, item)| (*key, *value, r.item_key(item))).collect();
            let _ = r.block_entity_part(&kind, EntityPart { block, ticks: *ticks, fitted });
        }
        works::register(r);
        link::register(r);
        power::register(r);
        machines::register(r);
        for block in [link::LINK, machines::EMC_COLLECTOR, machines::FLOWER] {
            let key = r.item_key(block);
            r.item_part(key, OwnerPart);
        }
    }

    /// A world is opening or `/reload` ran: read the pack's files again and hand its recipes
    /// to the data load.
    fn data_pack_files(&self, _: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let config = load_config();
        let Ok(entries) = std::fs::read_dir(config.join("recipes")) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok(bytes) = std::fs::read(&path) {
                event.files.push((format!("recipe/incremental:pack/{stem}"), bytes));
            }
        }
    }

    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        // Nothing noted in the world that was open before holds in this one.
        machines::forget();
        power::forget();
        if let Ok(mut map) = LAST_EMC.lock() {
            *map = None;
        }
        load_config();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let tick = TICKS.fetch_add(1, Ordering::Relaxed);
        let players: Vec<u128> = host
            .players()
            .server_players()
            .into_iter()
            .map(|p| p.uuid())
            .collect();
        for player in &players {
            let Some(profile) = state::profile(host, *player) else {
                continue;
            };
            if !profile.init && layout::present() {
                layout::settle(host, *player);
            }
            if tick % 20 != 0 {
                continue;
            }
            let Some(who) = host.player(*player) else {
                continue;
            };
            if profile.init && !profile.free {
                state::update(host, *player, |p| p.seconds += 1);
            }
            let before = LAST_EMC
                .lock()
                .ok()
                .and_then(|mut map| map.get_or_insert_with(HashMap::new).insert(*player, profile.emc));
            if let Some(before) = before {
                if profile.emc != before {
                    let line = if profile.emc > before {
                        format!("EMC {}  (+{}/s)", fmt(profile.emc), fmt(profile.emc - before))
                    } else {
                        format!("EMC {}", fmt(profile.emc))
                    };
                    bar_quiet(host, who, line);
                }
            }
            if tick % 100 == 0 {
                let carried: Vec<String> = who
                    .inventory_slots(host)
                    .unwrap_or_default()
                    .iter()
                    .map(|(_, stack)| stack_id(host, stack))
                    .collect();
                if carried.iter().any(|i| i == "incremental:sated_chestplate") {
                    who.set_food_level(host, 20);
                    who.set_saturation(host, 5.0);
                }
                if carried.iter().any(|i| i == "incremental:spring_sash") {
                    if let Some(name) = who.name(host) {
                        let _ = host
                            .commands()
                            .run_console_command(&format!("effect give {name} minecraft:jump_boost 8 1 true"));
                    }
                }
            }
        }
    }

    fn player_respawned(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        layout::respawn(host, event.player);
    }

    fn player_respawn_position(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnPositionEvent<'_>) {
        layout::respawn_without_bed(host, event);
    }

    /// A player's game knows the recipes of the mods, not those of the world's data packs, where a
    /// pack keeps its own: send them, so recipe viewers list them too.
    fn datapack_sync(&self, _: &mut dyn ServerHost, event: &mut DatapackSyncEvent<'_>) {
        let crafting = "minecraft:crafting";
        if !event.recipe_types.iter().any(|kind| kind == crafting) {
            event.recipe_types.push(crafting.to_owned());
        }
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let block = level.state_block(event.state).unwrap_or("");
        if matches!(block, machines::DRAWER | machines::FURNACE) {
            if let Some(nbt) = event.block_entity.and_then(|entity| level.block_entity_data(entity)) {
                for drop in event.drops.iter_mut() {
                    machines::keep_data(level, block, &nbt, &mut drop.stack);
                }
            }
        }
        Flow::Continue
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        machines::placeable_drops(host, event.drops);
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        if !matches!(click.hand, Hand::Main) {
            return Flow::Continue;
        }
        let stack = click.stack.filter(|stack| stack.count() > 0);
        let used = match host {
            HostSide::Client(host) => {
                let held = stack.map_or(String::new(), |stack| stack_id(host, stack));
                use_of(host, click.player, click.pos, &held).is_some()
            }
            HostSide::Server(host) => {
                let held = stack.map_or(String::new(), |stack| stack_id(host, stack));
                match use_of(host, click.player, click.pos, &held) {
                    Some(Use::Table) => {
                        table::open(host, click.player);
                        true
                    }
                    Some(Use::Guide) => {
                        guide::open(host, click.player);
                        true
                    }
                    Some(Use::Block) => {
                        let count = stack.map_or(0, ItemStack::count);
                        machines::interact(host, click.pos, click.player, &held, count)
                    }
                    None => false,
                }
            }
        };
        if used {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The pocket tablet and the guide also open with a right click at nothing.
    fn right_click_item(&self, host: HostSide<'_>, event: &mut RightClickItemEvent<'_>) -> Flow {
        let click = event.click;
        match host {
            HostSide::Client(host) => {
                if !matches!(stack_id(host, click.stack).as_str(), "incremental:pocket_table" | "incremental:guide") {
                    return Flow::Continue;
                }
            }
            HostSide::Server(host) => match stack_id(host, click.stack).as_str() {
                "incremental:pocket_table" => table::open(host, click.player),
                "incremental:guide" => guide::open(host, click.player),
                _ => return Flow::Continue,
            },
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        table::clicked(host, event.uuid, event.window, event.slot, event.button, event.mode);
    }

    fn menu_closed(&self, _: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        table::closed(event.uuid, event.window);
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("emc"));
        event.commands.push(Command::new("guide"));
        event.commands.push(Command::op("incremental emc <amount:integer>", 2));
        event.commands.push(Command::op("incremental room", 2));
        event.commands.push(Command::op("incremental info", 2));
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let invocation = event.command;
        let first = invocation.literals.first().map(String::as_str);
        if !matches!(first, Some("emc" | "guide" | "incremental")) {
            return Flow::Continue;
        }
        let Some(who) = invocation.player() else {
            let _ = host.commands().feedback(Text::literal("Only a player can run this.".to_owned()));
            return Flow::Cancel;
        };
        let player = who.uuid();
        let line = match (first, invocation.literals.get(1).map(String::as_str)) {
            (Some("emc"), _) => {
                let amount = state::profile(host, player).map(|p| p.emc).unwrap_or(0);
                format!("You have {} EMC.", fmt(amount))
            }
            (Some("guide"), _) => {
                guide::open(host, player);
                return Flow::Cancel;
            }
            (Some("incremental"), Some("emc")) => {
                let Some(CommandArgumentValue::Integer(amount)) = invocation.argument("amount") else {
                    return Flow::Continue;
                };
                let amount = u128::try_from(*amount).unwrap_or(0);
                state::add_emc(host, player, amount);
                format!("Added {} EMC.", fmt(amount))
            }
            (Some("incremental"), Some("info")) => {
                let config = load_config();
                format!(
                    "Config folder: {} (room {}).",
                    config.display(),
                    if layout::present() { "found" } else { "not found" }
                )
            }
            (Some("incremental"), Some("room")) => {
                state::update(host, player, |p| p.init = false);
                if layout::present() {
                    "Taking you to the room.".to_owned()
                } else {
                    "No room is installed (config/incremental/layout.txt).".to_owned()
                }
            }
            _ => return Flow::Continue,
        };
        let _ = host.commands().feedback(Text::literal(line));
        Flow::Cancel
    }
}
