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
//! After the pack's chapters come two of the mod's own: how the blocks work, and what the crusher
//! and the mana pool make.

use std::path::Path;
use std::sync::RwLock;

use mod_api::{GameMode, ItemStack, MenuReplace, PlayerRef, ServerHost, Text};

use crate::table::{button, label, set_open, Open, PAGE};
use crate::util::{max_stack, named, stack_id, stack_of, tell};
use crate::{machines, state, works};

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
    /// Set on a recipe: the block that works its icon into these items, each with its count and
    /// its chance in a thousand. There is nothing to complete then.
    pub recipe: Option<(&'static str, Vec<works::Gives>)>,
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
     "Right click the table. Click a stack in your inventory to burn it for EMC; the first one you burn is learned. Click a learned item to buy it back with EMC. Ores and metal dusts are worth nothing until they are smelted."),
    ("Personal EMC Link", "incremental:emc_link",
     "Whatever a hopper, a duct or a machine hands to your link becomes your EMC, and so does what you put in its slots: right click it to open it. Nothing is learned that way, so learn an item at the table first."),
    ("Endless Drawer", "incremental:source_drawer",
     "A drawer never runs out. A hopper below it or a duct beside it takes from it. In adventure mode your hands cannot."),
    ("Item Duct and Servo", "incremental:item_duct",
     "Right click a duct that touches a drawer with a Servo: every three seconds it sends eight items to the machine, crate or chest the duct line touches. A High-Speed Servo sends 64 every half second, and a click with one on a duct that has a Servo swaps the two. Sneak and right click with an empty hand to take the servo back."),
    ("Item Conduit", "incremental:conduit",
     "A conduit is a duct with its own motor: four items about twice a second. Right click the one that touches the drawer to switch it on or off, as often as you like."),
    ("Power", "incremental:energy_cell",
     "The Endless Energy Cell never runs down. Its energy ducts bring power to every machine they touch, and each machine stores some: hold the pointer over the red bar on its screen."),
    ("Powered Furnace", "incremental:furnace",
     "Right click it to open its screen. It smelts ores, dusts, cobblestone and sand. A right click with a machine kit makes it faster. After that it has room for an Ore Doubling Augment: two ingots from each ore for half as much power again, but then it takes nothing except ores. The Output button sends what it makes into the block below; switch it off to keep it."),
    ("Crusher and Alloy Smelter", "incremental:crusher",
     "Neither runs without a Capacitor: right click the machine with one, or put it in its slot. The crusher turns an ore into two dusts, sometimes with something else besides; the smelter turns three dusts at a time into ingots. A Dense Capacitor makes either five times as fast. Grinding Balls in a crusher give more for less power. Their Output button is off at first."),
    ("Open Crate, Mana Pool, Item Collector", "incremental:mana_pool",
     "A crate drops what it is given. A pool infuses string, redstone and iron ingots dropped into it. A collector next to your link sweeps up what has lain within five blocks of it for two and a half seconds and has a value, so be quick to pick up what you want to learn. A right click switches a collector off and on. It leaves servos, watches and ducts that broke off alone."),
    ("Pedestal and Watch of Hours", "incremental:pedestal",
     "A Watch of Hours on a pedestal speeds up machines, Fading Collectors and flowers within four blocks. A machine then uses power faster than it comes in, so it ends up about four times as fast. Ducts and Item Collectors are not sped up."),
    ("Fuel and Matter", "incremental:eternal_fuel",
     "A Catalyst Stone (redstone, glowstone dust and a diamond) is not used up by crafting. With it, four coal make Dense Coal, four of those Radiant Fuel, four of those Eternal Fuel. Eight Eternal Fuel around a diamond block make Dark Matter; six with three Dark Matter make Red Matter; six with three Red Matter make Magenta Matter."),
    ("Collectors and Flowers", "incremental:emc_collector",
     "A Fading Collector and an EMC Flower make EMC for whoever placed them."),
    ("Recipes", "minecraft:crafting_table",
     "The recipe book at the crafting table has every recipe of these rooms. What the crusher and the pool make is in the next chapter."),
    ("Sash and Chestplate", "incremental:spring_sash",
     "The Spring Sash and the Chestplate of Plenty work from anywhere in your inventory. There is nothing to put on."),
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

/// What the machines make, read from their own tables.
fn recipes() -> Chapter {
    let crushed = works::crushing().map(|(input, gives)| (input, "a Crusher", gives.to_vec()));
    let infused = machines::infusing().map(|(input, made)| (input, "a Mana Pool", vec![(made, 1, 1000)]));
    Chapter {
        title: "Machine recipes".to_owned(),
        icon: "incremental:crusher".to_owned(),
        quests: crushed
            .chain(infused)
            .map(|(input, by, gives)| Quest {
                id: format!("recipe {input}"),
                icon: input.to_owned(),
                recipe: Some((by, gives)),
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
    chapters.push(recipes());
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
            let mut lore: Vec<Text> = Vec::new();
            if let Some((by, gives)) = &quest.recipe {
                for (item, count, chance) in gives {
                    let odds = match chance {
                        1000 => String::new(),
                        _ => format!(", {}% of the time", f64::from(*chance) / 10.0),
                    };
                    lore.push(named(host, format!("{count} x "), item, &odds));
                }
                if *by == "a Crusher" {
                    lore.push(Text::literal("More with a Grinding Ball in it"));
                }
                let title = named(host, "", &quest.icon, &format!(" in {by}"));
                out[i] = label(host, &quest.icon, &title, &lore);
                continue;
            }
            for line in &quest.text {
                lore.extend(wrap(line, 44).into_iter().map(Text::literal));
            }
            for task in &quest.tasks {
                match task {
                    Task::Item { id, count, consume } => {
                        let taken = if *consume { " (taken)" } else { "" };
                        lore.push(named(host, format!("Needs: {count} x "), id, taken));
                    }
                    Task::Check => {}
                }
            }
            for reward in &quest.rewards {
                match reward {
                    Reward::Item { id, count } => lore.push(named(host, format!("Reward: {count} x "), id, "")),
                    Reward::Survival => lore.push(Text::literal("Reward: survival mode")),
                    Reward::Playtime => lore.push(Text::literal("Reward: your time")),
                    Reward::Tell(_) => {}
                }
            }
            let finished = done.contains(&quest.id);
            let waiting: Vec<&String> = quest.deps.iter().filter(|d| !done.contains(d)).collect();
            lore.push(Text::literal(match waiting.first() {
                _ if finished => "Done".to_owned(),
                Some(first) => format!("Locked: finish \"{}\" first", find_title(&all, first)),
                None => "Click to complete".to_owned(),
            }));
            let icon = if quest.icon.is_empty() { "minecraft:paper" } else { quest.icon.as_str() };
            let title = Text::literal(title_of(quest));
            let mut stack = label(host, icon, &title, &lore)
                .or_else(|| label(host, "minecraft:paper", &title, &lore));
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
        let count = if c.quests.iter().any(|q| q.recipe.is_some()) {
            format!("{total} recipes")
        } else {
            format!("{finished} of {total} done")
        };
        let mut stack = button(host, icon, &c.title, &[count]);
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
    if quest.recipe.is_some()
        || profile.done.contains(&quest.id)
        || quest.deps.iter().any(|d| !profile.done.contains(d))
    {
        return;
    }
    for task in &quest.tasks {
        if let Task::Item { id, count, .. } = task {
            let have = count_of(host, who, id);
            if have < *count {
                let line = named(host, format!("You need {count} x "), id, &format!(" (you have {have})."));
                let _ = who.tell(host, line);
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
                let mut left = *count;
                while left > 0 {
                    let part = left.min(max_stack(host, id));
                    let Some(stack) = stack_of(host, id, part) else {
                        break;
                    };
                    let _ = who.give_stack(host, stack);
                    left -= part;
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
