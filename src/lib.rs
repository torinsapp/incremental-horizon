//! Incremental for Horizon: EMC rooms.
//!
//! A player learns items at a transmutation table, buys them back with EMC, and builds lines of
//! endless drawers, ducts and machines that feed a personal EMC link. The mod supplies the
//! blocks, the items and the rules; a pack supplies the room, its recipes and its guide as files
//! in `config/incremental/` (see `layout.rs`, `guide.rs` and `emc.rs`).

mod emc;
mod guide;
mod layout;
mod machines;
mod state;
mod table;
mod util;
mod vanilla;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use mod_api::{
    self, BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent,
    BlockPart, Command, CommandArgumentValue, Compound, DataPackFilesEvent, Flow, Hand, Hooks,
    Host, HostSide, InteractionResult, ItemPart, MenuClickedEvent, MenuClosedEvent,
    OnBlockPlacedByEvent, PlayerRespawnedEvent, RegisterCommandsEvent, Registrar,
    RegistrationContext, RightClickBlockEvent, RightClickItemEvent, RunModCommandEvent,
    InstanceDirectory, OnDestroyedByPlayerEvent, ServerHost, ServerStartedEvent, ServerTickEvent, ServerTickPhase, Text,
};

use util::{bar_quiet, block_id, fmt, set_s, stack_id};

/// One of the mod's block entities: it ticks if its block does anything on its own.
struct EntityPart {
    block: &'static str,
    ticks: bool,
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
}

/// A broken duct gives back the servo fitted to it.
struct DuctPart;

#[mod_api::horizon_part]
impl BlockPart for DuctPart {
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        machines::drop_servo(host, event.pos);
        None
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
            let _ = r.block_entity_part(&kind, EntityPart { block, ticks: *ticks });
        }
        let duct = r.block_key(machines::DUCT);
        r.block_part(duct, DuctPart);
        for block in [machines::LINK, machines::EMC_COLLECTOR, machines::FLOWER] {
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

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if !matches!(click.hand, Hand::Main) {
            return Flow::Continue;
        }
        let Some(level) = host.level(click.dimension.key().id()) else {
            return Flow::Continue;
        };
        let held = click
            .stack
            .filter(|stack| stack.count() > 0)
            .map(|stack| (stack_id(host, stack), stack.count()));
        let used = match held.as_ref().map(|(item, _)| item.as_str()) {
            Some("incremental:pocket_table") => {
                table::open(host, click.player);
                true
            }
            Some("incremental:guide") => {
                guide::open(host, click.player);
                true
            }
            _ => {
                let block = block_id(host, level, click.pos);
                let item = held.as_ref().map_or("", |(item, _)| item.as_str());
                machines::answers(&block)
                    && !machines::goes_on(item, &block)
                    && machines::interact(host, level, click.pos, click.player, held)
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
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        match stack_id(host, click.stack).as_str() {
            "incremental:pocket_table" => table::open(host, click.player),
            "incremental:guide" => guide::open(host, click.player),
            _ => return Flow::Continue,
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
