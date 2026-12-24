//! The room guide: chapters of entries, each with something to have or do and maybe a reward.
//! It is a chest menu: the top rows are the chapter's entries, the bottom row picks a chapter.
//!
//! A pack writes its entries in `config/incremental/guide.txt`, tab separated:
//!
//! ```text
//! chapter  White Room  minecraft:white_concrete
//! quest    q1  Welcome
//! icon     incremental:stone_table
//! text     One line of the description.
//! dep      q0
//! task     item   minecraft:coal  1  0      (id, count, 1 when the items are taken)
//! task     check
//! reward   item   incremental:servo  1
//! reward   survival | playtime | tell <text>
//! ```
//!
//! Without a file the guide holds only the built-in chapter that explains the blocks.

use std::path::Path;
use std::sync::RwLock;

use mod_api::{GameMode, ItemStack, MenuReplace, PlayerRef, ServerHost, Text};

use crate::state;
use crate::table::{button, set_open, Open, PAGE};
use crate::util::{stack_id, stack_of, tell};

#[derive(Clone)]
pub enum Task {
    Item { id: String, count: u32, consume: bool },
    Check,
}

#[derive(Clone)]
pub enum Reward {
    Item { id: String, count: u32 },
    Survival,
    Playtime,
    Tell(String),
}

#[derive(Clone, Default)]
pub struct Quest {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub text: Vec<String>,
    pub deps: Vec<String>,
    pub tasks: Vec<Task>,
    pub rewards: Vec<Reward>,
}

#[derive(Clone, Default)]
pub struct Chapter {
    pub title: String,
    pub icon: String,
    pub quests: Vec<Quest>,
}

static GUIDE: RwLock<Vec<Chapter>> = RwLock::new(Vec::new());

const BASICS: &[(&str, &str, &str)] = &[
    ("Transmutation Table", "incremental:stone_table",
     "Right click the table. Click a stack in your inventory to burn it for EMC; the first one you burn is learned. Click a learned item to buy it back with EMC. Ores and dusts are worth nothing until they are smelted."),
    ("Personal EMC Link", "incremental:emc_link",
     "Whatever a machine or a duct hands to your link becomes your EMC. Nothing is learned that way, so learn an item at the table first."),
    ("Endless Drawer", "incremental:source_drawer",
     "A drawer never runs out. Right click it for a stack, or let a duct pull from it."),
    ("Item Duct and Servo", "incremental:item_duct",
     "Right click a duct that touches a drawer with a Servo. It then feeds the machines the duct line reaches. A High-Speed Servo moves far more."),
    ("Item Conduit", "incremental:conduit",
     "A conduit is a duct with its own motor. Right click it to switch extracting on or off."),
    ("Powered Furnace", "incremental:furnace",
     "Smelts what it is given and hands the result to the block below. Right click with items to load it, with an empty hand to take what it holds, and sneak-click to switch auto-output. Kits make it faster. The Ore Doubling Augment doubles ore, costs half as much time again, and leaves the furnace taking nothing but ore."),
    ("Crusher and Alloy Smelter", "incremental:crusher",
     "Both need a Capacitor: right click the machine with one. The crusher turns ore into dust, sometimes with a by-product; the smelter turns dust into ingots. A Dense Capacitor makes either five times as fast. Grinding Balls loaded into a crusher give more dust and make it quicker."),
    ("Open Crate, Mana Pool, Item Collector", "incremental:mana_pool",
     "A crate drops what it is given. A pool infuses string, redstone and iron ingots dropped into it. A collector next to your link sweeps up finished items within three blocks."),
    ("Pedestal and Watch of Hours", "incremental:pedestal",
     "A Watch of Hours on a pedestal speeds up every machine and duct within four blocks."),
    ("Fuel and Matter", "incremental:eternal_fuel",
     "A Catalyst Stone (redstone, glowstone dust and a diamond) is not used up by crafting. With it, four coal make Dense Coal, four of those Radiant Fuel, four of those Eternal Fuel. Eight Eternal Fuel around a diamond block make Dark Matter; six with three Dark Matter make Red Matter; six with three Red Matter make Magenta Matter."),
    ("Collectors and Flowers", "incremental:emc_collector",
     "A Fading Collector and an EMC Flower make EMC for whoever placed them."),
];

fn basics() -> Chapter {
    Chapter {
        title: "How things work".to_owned(),
        icon: "minecraft:book".to_owned(),
        quests: BASICS
            .iter()
            .enumerate()
            .map(|(i, (title, icon, text))| Quest {
                id: format!("basics{i}"),
                title: (*title).to_owned(),
                icon: (*icon).to_owned(),
                text: vec![(*text).to_owned()],
                tasks: vec![Task::Check],
                ..Quest::default()
            })
            .collect(),
    }
}

pub fn load(config: &Path) {
    let mut chapters: Vec<Chapter> = Vec::new();
    if let Ok(text) = std::fs::read_to_string(config.join("guide.txt")) {
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').map(str::trim).collect();
            let get = |i: usize| f.get(i).copied().unwrap_or("");
            match get(0) {
                "chapter" => chapters.push(Chapter {
                    title: get(1).to_owned(),
                    icon: get(2).to_owned(),
                    quests: Vec::new(),
                }),
                "quest" => {
                    if let Some(chapter) = chapters.last_mut() {
                        chapter.quests.push(Quest {
                            id: get(1).to_owned(),
                            title: get(2).to_owned(),
                            ..Quest::default()
                        });
                    }
                }
                kind => {
                    let Some(quest) = chapters.last_mut().and_then(|c| c.quests.last_mut()) else {
                        continue;
                    };
                    match (kind, get(1)) {
                        ("icon", icon) => quest.icon = icon.to_owned(),
                        ("text", line) => quest.text.push(line.to_owned()),
                        ("dep", dep) => quest.deps.push(dep.to_owned()),
                        ("task", "item") => quest.tasks.push(Task::Item {
                            id: get(2).to_owned(),
                            count: get(3).parse().unwrap_or(1),
                            consume: get(4) == "1",
                        }),
                        ("task", "check") => quest.tasks.push(Task::Check),
                        ("reward", "item") => quest.rewards.push(Reward::Item {
                            id: get(2).to_owned(),
                            count: get(3).parse().unwrap_or(1),
                        }),
                        ("reward", "survival") => quest.rewards.push(Reward::Survival),
                        ("reward", "playtime") => quest.rewards.push(Reward::Playtime),
                        ("reward", "tell") => quest.rewards.push(Reward::Tell(get(2).to_owned())),
                        _ => {}
                    }
                }
            }
        }
    }
    chapters.push(basics());
    if let Ok(mut slot) = GUIDE.write() {
        *slot = chapters;
    }
}

fn chapters() -> Vec<Chapter> {
    GUIDE.read().map(|g| g.clone()).unwrap_or_default()
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + word.len() + 1 > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn item_name(host: &dyn ServerHost, id: &str) -> String {
    stack_of(host, id, 1)
        .and_then(|stack| stack.display_name_plain(host))
        .unwrap_or_else(|| id.to_owned())
}

fn count_of(host: &dyn ServerHost, who: PlayerRef, id: &str) -> u32 {
    who.inventory_slots(host)
        .unwrap_or_default()
        .iter()
        .filter(|(_, stack)| stack_id(host, stack) == id)
        .map(|(_, stack)| stack.count())
        .sum()
}

fn take(host: &mut dyn ServerHost, who: PlayerRef, id: &str, mut count: u32) {
    for (slot, stack) in who.inventory_slots(host).unwrap_or_default() {
        if count == 0 {
            break;
        }
        if stack_id(host, &stack) != id {
            continue;
        }
        let have = stack.count();
        let used = have.min(count);
        count -= used;
        let left = if used == have {
            None
        } else {
            let mut rest = stack;
            rest.set_count(have - used).ok().map(|()| rest)
        };
        let _ = who.set_inventory_slot(host, slot, left);
    }
}

fn title_of(quest: &Quest) -> String {
    if !quest.title.is_empty() {
        return quest.title.clone();
    }
    quest
        .text
        .first()
        .map(|line| line.chars().take(40).collect())
        .unwrap_or_else(|| "Entry".to_owned())
}

fn find_title(all: &[Chapter], id: &str) -> String {
    all.iter()
        .flat_map(|c| c.quests.iter())
        .find(|q| q.id == id)
        .map(title_of)
        .unwrap_or_else(|| id.to_owned())
}

fn items(host: &mut dyn ServerHost, player: u128, chapter: usize) -> Vec<Option<ItemStack>> {
    let all = chapters();
    let done = state::profile(host, player).map(|p| p.done).unwrap_or_default();
    let mut out: Vec<Option<ItemStack>> = vec![None; 54];
    if let Some(current) = all.get(chapter) {
        for (i, quest) in current.quests.iter().take(PAGE).enumerate() {
            let mut lore: Vec<String> = Vec::new();
            for line in &quest.text {
                lore.extend(wrap(line, 44));
            }
            for task in &quest.tasks {
                match task {
                    Task::Item { id, count, consume } => lore.push(format!(
                        "Needs: {count} x {}{}",
                        item_name(host, id),
                        if *consume { " (taken)" } else { "" }
                    )),
                    Task::Check => {}
                }
            }
            for reward in &quest.rewards {
                match reward {
                    Reward::Item { id, count } => lore.push(format!("Reward: {count} x {}", item_name(host, id))),
                    Reward::Survival => lore.push("Reward: survival mode".to_owned()),
                    Reward::Playtime => lore.push("Reward: your time".to_owned()),
                    Reward::Tell(_) => {}
                }
            }
            let finished = done.contains(&quest.id);
            let waiting: Vec<&String> = quest.deps.iter().filter(|d| !done.contains(d)).collect();
            if finished {
                lore.push("Done".to_owned());
            } else if let Some(first) = waiting.first() {
                lore.push(format!("Locked: finish \"{}\" first", find_title(&all, first)));
            } else {
                lore.push("Click to complete".to_owned());
            }
            let icon = if quest.icon.is_empty() { "minecraft:paper" } else { quest.icon.as_str() };
            let mut stack = button(host, icon, &title_of(quest), &lore)
                .or_else(|| button(host, "minecraft:paper", &title_of(quest), &lore));
            if let Some(stack) = stack.as_mut() {
                stack.set_glint_override(host, Some(finished));
            }
            out[i] = stack;
        }
    }
    for (i, c) in all.iter().take(9).enumerate() {
        let icon = if c.icon.is_empty() { "minecraft:book" } else { c.icon.as_str() };
        let total = c.quests.len();
        let finished = c.quests.iter().filter(|q| done.contains(&q.id)).count();
        let mut stack = button(host, icon, &c.title, &[format!("{finished} of {total} done")]);
        if let Some(stack) = stack.as_mut() {
            stack.set_glint_override(host, Some(i == chapter));
        }
        out[45 + i] = stack;
    }
    out
}

pub fn open(host: &mut dyn ServerHost, player: u128) {
    let shown = items(host, player, 0);
    let title = Text::literal("Room Guide".to_owned());
    if let Ok(Some(window)) = host.open_menu(player, 6, title, shown, MenuReplace::CloseFirst) {
        set_open(player, Some(Open::Guide { window, chapter: 0 }));
    }
}

fn refresh(host: &mut dyn ServerHost, player: u128, window: i32, chapter: usize) {
    let shown = items(host, player, chapter);
    let _ = host.menu_set_items(player, window, shown);
    set_open(player, Some(Open::Guide { window, chapter }));
}

pub fn clicked(host: &mut dyn ServerHost, player: u128, window: i32, chapter: usize, slot: i32) {
    if slot < 0 {
        return;
    }
    let slot = slot as usize;
    let all = chapters();
    if (45..54).contains(&slot) {
        if slot - 45 < all.len() {
            refresh(host, player, window, slot - 45);
        }
        return;
    }
    let Some(quest) = all.get(chapter).and_then(|c| c.quests.get(slot)) else {
        return;
    };
    let Some(who) = host.player(player) else {
        return;
    };
    let Some(profile) = state::profile(host, player) else {
        return;
    };
    if profile.done.contains(&quest.id) || quest.deps.iter().any(|d| !profile.done.contains(d)) {
        return;
    }
    for task in &quest.tasks {
        if let Task::Item { id, count, .. } = task {
            let have = count_of(host, who, id);
            if have < *count {
                let name = item_name(host, id);
                tell(host, who, format!("You need {count} x {name} (you have {have})."));
                return;
            }
        }
    }
    for task in &quest.tasks {
        if let Task::Item { id, count, consume: true } = task {
            take(host, who, id, *count);
        }
    }
    for reward in &quest.rewards {
        match reward {
            Reward::Item { id, count } => {
                if let Some(stack) = stack_of(host, id, *count) {
                    let _ = who.give_stack(host, stack);
                }
            }
            Reward::Survival => {
                who.set_game_mode(host, GameMode::Survival);
                state::update(host, player, |p| p.free = true);
                tell(host, who, "You are free: survival mode.");
            }
            Reward::Playtime => {
                let s = profile.seconds;
                tell(host, who, format!("Your time: {} minutes {} seconds.", s / 60, s % 60));
            }
            Reward::Tell(text) => tell(host, who, text.clone()),
        }
    }
    let id = quest.id.clone();
    state::update(host, player, |p| p.done.push(id));
    refresh(host, player, window, chapter);
}
