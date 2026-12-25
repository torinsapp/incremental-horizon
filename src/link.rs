//! The EMC link: whatever gets into it becomes its owner's EMC. Nothing is learned that way.
//!
//! Its owner can open it and put stacks in its slots. Hoppers, cables, ducts and machines hand it
//! items through `accept`; the slots are for the owner's hands alone.
//!
//! Saved: `Owner`, and `Stored`, the EMC it keeps until the owner is there to have it. The
//! collectors and flowers use both the same way.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    ClientHost, Compound, Host, LevelRef, MenuContainer, MenuPart, MenuSlotRulesEvent, ModContainer,
    PlayerRef, Registrar, Screen, ScreenDrawEvent, ScreenEvent, ScreenSlot, ServerHost,
};

use crate::util::{bar, fmt, get_s, level_in_place, set_s, stack_id};
use crate::{emc, machines, state};

pub const LINK: &str = "incremental:emc_link";

pub const SLOTS: usize = 18;
/// The numbers of its menu: the owner's EMC, 15 bits in each.
const NUMBERS: usize = 9;

pub fn owner(nbt: &Compound) -> Option<u128> {
    get_s(nbt, "Owner").parse().ok()
}

/// Keep `amount` more EMC in the block until its owner can have it.
pub fn keep(nbt: &mut Compound, amount: u128) {
    let stored = get_s(nbt, "Stored").parse::<u128>().unwrap_or(0);
    set_s(nbt, "Stored", &stored.saturating_add(amount).to_string());
}

/// Pay out what the block keeps, if its owner is there; answers whether it did.
pub fn pay(host: &mut dyn ServerHost, nbt: &mut Compound) -> bool {
    let stored = get_s(nbt, "Stored").parse::<u128>().unwrap_or(0);
    let Some(owner) = owner(nbt) else {
        return false;
    };
    if stored == 0 || !state::add_emc(host, owner, stored) {
        return false;
    }
    set_s(nbt, "Stored", "0");
    true
}

/// Hand `count` of `item` to the link at `pos`; answers how many it took.
pub fn accept(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &str, count: u32) -> u32 {
    let value = emc::value(item);
    let Some(nbt) = machines::data(host, level, pos).filter(|nbt| value > 0 && owner(nbt).is_some()) else {
        return 0;
    };
    // It is paid out at the link's next tick: a hopper can still take its item back until then.
    let mut kept = Compound::new();
    set_s(&mut kept, "Stored", &get_s(&nbt, "Stored"));
    keep(&mut kept, value * u128::from(count));
    if machines::merge(host, level, pos, kept) { count } else { 0 }
}

/// A click with no block to place: its owner may look in.
pub fn click(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], who: PlayerRef) {
    let owner = machines::data(host, level, pos).and_then(|nbt| owner(&nbt));
    if owner == Some(who.uuid()) {
        if let Some(entity) = host.block_entity(level, pos) {
            let _ = who.open_menu(host, entity);
        }
        return;
    }
    bar(host, who, match owner {
        Some(_) => "EMC link: this one is another player's",
        None => "EMC link: it has no owner, place it by hand",
    });
}

#[derive(Clone)]
struct LinkPart;

#[mod_api::horizon_part]
impl BlockPart for LinkPart {}

#[mod_api::horizon_part]
impl MenuPart for LinkPart {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if matches!(event.container, MenuContainer::Main) {
            event.may_place &= emc::value(&stack_id(host, event.stack)) > 0;
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for LinkPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(owner) = owner(&event.entity.nbt) else {
            return;
        };
        let mut nbt = event.entity.nbt.clone();
        let mut changed = false;
        for slot in &mut event.entity.items {
            let worth = slot.as_ref().map_or(0, |stack| emc::value(&stack_id(host, stack)) * u128::from(stack.count()));
            if worth > 0 {
                keep(&mut nbt, worth);
                *slot = None;
                changed = true;
            }
        }
        changed |= pay(host, &mut nbt);
        // The number on its screen, four times a second.
        let time = level_in_place(host).and_then(|level| level.game_time(host)).unwrap_or(0);
        if machines::due(time, event.pos, 5) {
            let emc = state::profile(host, owner).map_or(0, |p| p.emc);
            let data: Vec<i32> = (0..NUMBERS).map(|i| (emc >> (15 * i) & 0x7FFF) as i32).collect();
            if data != event.entity.data {
                event.entity.data = data;
                changed = true;
            }
        }
        if changed {
            event.entity.nbt = nbt;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let place = |i: usize| [8.0 + 18.0 * (i % 9) as f32, 36.0 + 18.0 * (i / 9) as f32];
        let slots = (0..SLOTS).map(|i| Some(ScreenSlot { position: place(i), no_item_icon: None }));
        Some(Screen {
            width: 176.0,
            height: 166.0,
            inventory_x: 8.0,
            inventory_y: 84.0,
            slots: slots.collect(),
            ..Screen::default()
        })
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let parts = event.data.iter().take(NUMBERS).enumerate();
        let emc = parts.fold(0, |emc, (i, part)| emc | (*part as u128 & 0x7FFF) << (15 * i));
        let [x, y] = event.origin;
        event.draw.text(&format!("Your EMC: {}", fmt(emc)), [x + 8.0, y + 21.0], 0xFF40_4040, false);
    }
}

pub fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("emc_link").blocks(&[LINK]).build();
    let _ = r.block_entity_part(&kind, LinkPart);
    let key = r.block_key(LINK);
    r.menu_part(LINK, LinkPart);
    r.block_container(
        &key,
        ModContainer {
            slots: SLOTS,
            faces: Default::default(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            menu: Some(LINK.to_owned()),
            facing: None,
        },
    );
}
