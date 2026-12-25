//! Small helpers shared by every part of the mod: saved-compound reads and writes, item
//! lookups, level lookups and number formatting.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use mod_api::{
    BlockState, Compound, Host, HostBlockStates, Identifier, ItemKey, ItemStack, LevelRef, PlayerRef, ServerHost,
    StateConstraint, Tag, Text,
};

pub fn tag<'a>(nbt: &'a Compound, key: &str) -> Option<&'a Tag> {
    let units: Vec<u16> = key.encode_utf16().collect();
    nbt.iter()
        .find(|(name, _)| name.0 == units)
        .map(|(_, tag)| tag)
}

pub fn get_i(nbt: &Compound, key: &str) -> i32 {
    match tag(nbt, key) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => i32::from(*v),
        Some(Tag::Short(v)) => i32::from(*v),
        _ => 0,
    }
}

pub fn get_i_or(nbt: &Compound, key: &str, default: i32) -> i32 {
    if tag(nbt, key).is_some() {
        get_i(nbt, key)
    } else {
        default
    }
}

pub fn set_i(nbt: &mut Compound, key: &str, value: i32) {
    nbt.insert(key.into(), Tag::Int(value));
}

pub fn get_s(nbt: &Compound, key: &str) -> String {
    match tag(nbt, key) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

pub fn set_s(nbt: &mut Compound, key: &str, value: &str) {
    nbt.insert(key.into(), Tag::String(value.into()));
}

pub fn get_list(nbt: &Compound, key: &str) -> Vec<String> {
    match tag(nbt, key) {
        Some(Tag::List(items)) => items
            .iter()
            .filter_map(|t| match t {
                Tag::String(s) => Some(s.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub fn set_list(nbt: &mut Compound, key: &str, values: &[String]) {
    nbt.insert(
        key.into(),
        Tag::List(values.iter().map(|v| Tag::String(v.as_str().into())).collect()),
    );
}

/// The item registered under `id`, if the world has it.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    let ident = Identifier::parse(id).ok()?;
    host.item_key(&ident)
}

/// A stack of `count` of `id`; `None` for an unknown item or a count it cannot hold.
pub fn stack_of(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

/// A stack's item id, `minecraft:stone`.
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

pub fn max_stack(host: &dyn Host, id: &str) -> u32 {
    item_key(host, id)
        .and_then(|key| host.max_stack_size(key))
        .unwrap_or(64)
        .max(1)
}

/// The level whose block entities the server ticks now.
pub fn level_in_place(host: &dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

pub fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level
        .block(host, pos)
        .map(|key| key.id(host))
        .unwrap_or_default()
}

/// `minecraft:hopper[facing=down]` as a block state; `None` for an unknown block or property.
pub fn parse_state(host: &dyn ServerHost, text: &str) -> Option<BlockState> {
    let (name, props) = match text.split_once('[') {
        Some((name, rest)) => (name, rest.trim_end_matches(']')),
        None => (text, ""),
    };
    let key = host.block_key(name)?;
    let constraints: Vec<StateConstraint> = props
        .split(',')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| StateConstraint::new(name.trim(), value.trim()))
        .collect();
    BlockState::of(&host.block_states(), key, &constraints).ok()
}

/// `before`, the item's name and `after` as one line. Each player's game writes the name in its
/// own language.
pub fn named(host: &dyn Host, before: impl Into<String>, id: &str, after: &str) -> Text {
    let name = stack_of(host, id, 1)
        .and_then(|stack| host.hover_name_text(&stack).ok())
        .unwrap_or_else(|| Text::literal(id.to_owned()));
    Text::literal(before.into()).append(name).append(Text::literal(after.to_owned()))
}

pub fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: impl Into<String>) {
    let _ = player.tell(host, Text::literal(line.into()));
}

/// When each player last got a status line, so the EMC ticker does not write over it.
static STATUS: Mutex<Option<HashMap<u128, Instant>>> = Mutex::new(None);

/// A status line over the hotbar. It stays up for a few seconds.
pub fn bar(host: &mut dyn ServerHost, player: PlayerRef, line: impl Into<String>) {
    if let Ok(mut map) = STATUS.lock() {
        map.get_or_insert_with(HashMap::new).insert(player.uuid(), Instant::now());
    }
    let _ = player.action_bar(host, Text::literal(line.into()));
}

/// A line over the hotbar that gives way to a recent status line.
pub fn bar_quiet(host: &mut dyn ServerHost, player: PlayerRef, line: impl Into<String>) {
    let held = STATUS
        .lock()
        .ok()
        .and_then(|map| map.as_ref().and_then(|m| m.get(&player.uuid()).copied()))
        .is_some_and(|at| at.elapsed().as_secs() < 3);
    if !held {
        let _ = player.action_bar(host, Text::literal(line.into()));
    }
}

/// `1234567` as `1,234,567`; past 10^15 as `1.23e18`.
pub fn fmt(value: u128) -> String {
    if value >= 1_000_000_000_000_000 {
        let digits = value.to_string();
        let exp = digits.len() - 1;
        return format!("{}.{}e{}", &digits[..1], &digits[1..3], exp);
    }
    let digits = value.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn offset(pos: [i32; 3], d: [i32; 3]) -> [i32; 3] {
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

pub const SIDES: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];
