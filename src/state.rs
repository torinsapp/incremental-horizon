//! What the mod saves per player: their EMC, the items they have learned, the guide entries
//! they have finished and whether the room has set them up.

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, ServerHost,
};

use crate::util::{get_i, get_list, get_s, set_i, set_list, set_s};

#[derive(Clone, Default)]
pub struct Profile {
    /// Decimal EMC; a `u128` so the late tiers fit.
    pub emc: u128,
    pub known: Vec<String>,
    /// The tome is learned: the player knows everything that has a value.
    pub all: bool,
    pub done: Vec<String>,
    /// The room has put this player in place (adventure mode, at the spawn point).
    pub init: bool,
    /// The player has finished: no longer held in adventure mode.
    pub free: bool,
    /// Seconds played since the room set the player up.
    pub seconds: i32,
}

pub static PROFILE: AttachmentType<Profile> = AttachmentType {
    namespace: "incremental",
    name: "profile",
    default: Profile::default,
    codec: Some(AttachmentCodec {
        encode: |p| {
            let mut c = Compound::new();
            set_s(&mut c, "emc", &p.emc.to_string());
            set_list(&mut c, "known", &p.known);
            set_i(&mut c, "all", i32::from(p.all));
            set_list(&mut c, "done", &p.done);
            set_i(&mut c, "init", i32::from(p.init));
            set_i(&mut c, "free", i32::from(p.free));
            set_i(&mut c, "seconds", p.seconds);
            Ok(c)
        },
        decode: |c: &Compound| {
            Ok::<Profile, AttachmentError>(Profile {
                emc: get_s(c, "emc").parse().unwrap_or(0),
                known: get_list(c, "known"),
                all: get_i(c, "all") != 0,
                done: get_list(c, "done"),
                init: get_i(c, "init") != 0,
                free: get_i(c, "free") != 0,
                seconds: get_i(c, "seconds"),
            })
        },
    }),
    copy_on_death: true,
    sync: false,
};

/// Whether the Overworld has its room.
static ROOM: AttachmentType<bool> = AttachmentType {
    namespace: "incremental",
    name: "room",
    default: || false,
    codec: Some(AttachmentCodec {
        encode: |built| {
            let mut c = Compound::new();
            set_i(&mut c, "built", i32::from(*built));
            Ok(c)
        },
        decode: |c: &Compound| Ok::<bool, AttachmentError>(get_i(c, "built") != 0),
    }),
    copy_on_death: false,
    sync: false,
};

pub fn room_built(host: &mut dyn ServerHost) -> bool {
    ROOM.get(host, Holder::Level).unwrap_or(false)
}

pub fn note_room(host: &mut dyn ServerHost) {
    let _ = ROOM.set(host, Holder::Level, true);
}

pub fn profile(host: &mut dyn ServerHost, player: u128) -> Option<Profile> {
    PROFILE.get(host, Holder::Player(player)).ok()
}

pub fn save(host: &mut dyn ServerHost, player: u128, profile: Profile) -> bool {
    PROFILE.set(host, Holder::Player(player), profile).is_ok()
}

/// Change a player's profile in place; false when the player is not there to hold it.
pub fn update(host: &mut dyn ServerHost, player: u128, change: impl FnOnce(&mut Profile)) -> bool {
    let Some(mut p) = profile(host, player) else {
        return false;
    };
    change(&mut p);
    save(host, player, p)
}

/// Add EMC to a player; false when they are offline (the caller keeps it for later).
pub fn add_emc(host: &mut dyn ServerHost, player: u128, amount: u128) -> bool {
    update(host, player, |p| p.emc = p.emc.saturating_add(amount))
}
