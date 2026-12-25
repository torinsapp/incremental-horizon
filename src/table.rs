//! The transmutation table: a chest menu the server draws. The top five rows list what the
//! player has learned; a click there buys items with EMC. A click on a stack in the player's own
//! inventory burns it for EMC and learns the item.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{HostTransaction, ItemPlace, ItemStack, MenuReplace, ServerHost, Text};

use crate::state::Profile;
use crate::util::{bar, fmt, item_key, max_stack, stack_id, stack_of, tell};
use crate::{emc, guide, state};

pub const PAGE: usize = 45;
/// Learning it teaches everything that has a value.
const TOME: &str = "incremental:tome";

/// The menu a player has open, by player UUID.
#[derive(Clone, Copy)]
pub enum Open {
    Table { window: i32, page: usize },
    Guide { window: i32, chapter: usize },
}

pub static OPEN: Mutex<Option<HashMap<u128, Open>>> = Mutex::new(None);

pub fn set_open(player: u128, open: Option<Open>) {
    if let Ok(mut map) = OPEN.lock() {
        let map = map.get_or_insert_with(HashMap::new);
        match open {
            Some(open) => {
                map.insert(player, open);
            }
            None => {
                map.remove(&player);
            }
        }
    }
}

pub fn get_open(player: u128) -> Option<Open> {
    OPEN.lock().ok().and_then(|map| map.as_ref().and_then(|m| m.get(&player).copied()))
}

/// A named stack used as a button or a label.
pub fn button(host: &dyn ServerHost, item: &str, name: &str, lore: &[String]) -> Option<ItemStack> {
    let lore: Vec<Text> = lore.iter().map(|l| Text::literal(l.clone())).collect();
    label(host, item, &Text::literal(name.to_owned()), &lore)
}

/// The same, for lines with item names in them.
pub fn label(host: &dyn ServerHost, item: &str, name: &Text, lore: &[Text]) -> Option<ItemStack> {
    let mut stack = stack_of(host, item, 1)?;
    let _ = stack.set_display(host, Some(name), lore);
    Some(stack)
}

/// The items a player can buy: in the order they were learned, or everything by name.
fn known(host: &dyn ServerHost, profile: &Profile) -> Vec<String> {
    if !profile.all {
        return profile.known.clone();
    }
    let mut all = emc::all();
    all.retain(|id| item_key(host, id).is_some());
    all
}

fn items(host: &mut dyn ServerHost, player: u128, page: usize) -> Vec<Option<ItemStack>> {
    let profile = state::profile(host, player).unwrap_or_default();
    let known = known(host, &profile);
    let mut out: Vec<Option<ItemStack>> = vec![None; 54];
    for (i, id) in known.iter().skip(page * PAGE).take(PAGE).enumerate() {
        if let Some(mut stack) = stack_of(host, id, 1) {
            let value = emc::value(id);
            let price = format!("{} EMC each{}", fmt(value), if value > profile.emc { ", more than you have" } else { "" });
            let lore = [
                Text::literal(price),
                Text::literal("Click: 1   Right click: 16   Shift click: a stack".to_owned()),
            ];
            let _ = stack.set_display(host, None, &lore);
            out[i] = Some(stack);
        }
    }
    let pages = known.len().div_ceil(PAGE).max(1);
    out[45] = button(host, "minecraft:arrow", "Previous page", &[]);
    out[49] = button(
        host,
        "minecraft:nether_star",
        &format!("EMC: {}", fmt(profile.emc)),
        &[
            format!("Page {} of {}", page + 1, pages),
            "Click a stack in your inventory to burn it for EMC.".to_owned(),
            "The first one you burn is learned. Right click burns one.".to_owned(),
        ],
    );
    out[53] = button(host, "minecraft:arrow", "Next page", &[]);
    out
}

pub fn open(host: &mut dyn ServerHost, player: u128) {
    let shown = items(host, player, 0);
    let title = Text::literal("Transmutation".to_owned());
    if let Ok(Some(window)) = host.open_menu(player, 6, title, shown, MenuReplace::CloseFirst) {
        set_open(player, Some(Open::Table { window, page: 0 }));
    }
}

fn refresh(host: &mut dyn ServerHost, player: u128, window: i32, page: usize) {
    let shown = items(host, player, page);
    let _ = host.menu_set_items(player, window, shown);
    set_open(player, Some(Open::Table { window, page }));
}

/// A player's EMC changed: write it in the table they have open.
pub fn show_emc(host: &mut dyn ServerHost, player: u128) {
    if let Some(Open::Table { window, page }) = get_open(player) {
        refresh(host, player, window, page);
    }
}

/// `menu_clicked` for any menu the mod has open for this player. `mode` is 0 for a click and 1 with
/// shift. The others do nothing here: a number key, F or Q over a slot, and what the game adds after
/// a double click.
pub fn clicked(host: &mut dyn ServerHost, player: u128, window: i32, slot: i32, button: i32, mode: i32) {
    if !matches!(mode, 0 | 1) {
        return;
    }
    match get_open(player) {
        Some(Open::Table { window: w, page }) if w == window => {
            table_click(host, player, window, page, slot, button, mode);
        }
        Some(Open::Guide { window: w, chapter }) if w == window => {
            guide::clicked(host, player, window, chapter, slot);
        }
        _ => {}
    }
}

pub fn closed(host: &mut dyn ServerHost, player: u128, window: i32) {
    match get_open(player) {
        Some(Open::Table { window: w, .. }) | Some(Open::Guide { window: w, .. }) if w == window => {
            set_open(player, None);
            // F over a slot shows this player a stack in the off hand that is not there, as the game
            // takes back only what is in the menu. Clearing the empty cursor sends the inventory again.
            let own = host.player(player).and_then(|who| who.container_menu(host));
            if let Some(own) = own.filter(|m| m.container_id(host) == Some(0) && matches!(m.carried(host), Some(None))) {
                own.discard_carried(host);
            }
        }
        _ => {}
    }
}

fn table_click(
    host: &mut dyn ServerHost,
    player: u128,
    window: i32,
    page: usize,
    slot: i32,
    button: i32,
    mode: i32,
) {
    let Some(who) = host.player(player) else {
        return;
    };
    if slot < 0 {
        return;
    }
    let slot = slot as usize;
    let profile = state::profile(host, player).unwrap_or_default();
    if slot < PAGE {
        let Some(id) = known(host, &profile).get(page * PAGE + slot).cloned() else {
            return;
        };
        let value = emc::value(&id);
        if value == 0 {
            return;
        }
        let limit = max_stack(host, &id);
        let want = if mode == 1 {
            limit
        } else if button == 1 {
            limit.min(16)
        } else {
            1
        };
        let afford = u32::try_from(profile.emc / value).unwrap_or(u32::MAX);
        let count = want.min(afford);
        if count == 0 {
            bar(host, who, format!("Not enough EMC: one costs {}", fmt(value)));
            refresh(host, player, window, page);
            return;
        }
        let Some(stack) = stack_of(host, &id, count) else {
            return;
        };
        if who.give_stack(host, stack).is_ok() {
            state::update(host, player, |p| {
                p.emc = p.emc.saturating_sub(value * u128::from(count));
            });
        }
        refresh(host, player, window, page);
        return;
    }
    if slot == 45 || slot == 53 {
        let pages = known(host, &profile).len().div_ceil(PAGE).max(1);
        let page = if slot == 45 {
            page.saturating_sub(1)
        } else {
            (page + 1).min(pages - 1)
        };
        refresh(host, player, window, page);
        return;
    }
    if slot < 54 {
        return;
    }
    // The player's own inventory: burn the stack.
    let Some(menu) = host.menu(player, window) else {
        return;
    };
    let place = ItemPlace::MenuSlot { menu, slot };
    let Some(stack) = place.stack(host) else {
        return;
    };
    let id = stack_id(host, &stack);
    let value = emc::value(&id);
    if value == 0 {
        // The line over the hotbar is behind the open menu.
        tell(host, who, "That has no EMC value.");
        return;
    }
    let Some(resource) = place.resource(host) else {
        return;
    };
    let count = if button == 1 { 1 } else { stack.count() };
    let moved = host.transaction(|host, tx| {
        if place.extract(host, tx, &resource, count) == count {
            Ok(())
        } else {
            Err(())
        }
    });
    if moved.is_ok() {
        state::update(host, player, |p| {
            p.emc = p.emc.saturating_add(value * u128::from(count));
            if !p.known.contains(&id) {
                p.known.push(id.clone());
            }
            p.all |= id == TOME;
        });
        if id == TOME {
            bar(host, who, "You know everything that has an EMC value now");
        }
    }
    refresh(host, player, window, page);
}
