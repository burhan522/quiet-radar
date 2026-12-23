// SPDX-License-Identifier: GPL-3.0-or-later
//! Puts the title's own short range rule on radar icons that otherwise stick to the radar's edge.
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use pengvin_mod::config::ConfigId;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};

/// Title build 1.0.2.1: the only one the offsets below are for.
const BUILD_1021: u32 = 1_794_606_036;
/// Pointer to the icon pool: +0 entries, +8 stride, +0xc capacity, +0x28 slot flags, +0x30 mask.
const POOL_RVA: usize = 0x7BC_6828;
const STRIDE: usize = 0x150;
const ADD_MODIFIER: u64 = 0x40E9_21D0_99D2_C9B5;
const REMOVE_MODIFIER: u64 = 0xC287_3E90_4FA6_2842;
const SHORT_RANGE: u32 = 0x5252_1B55; // blip_modifier_short_range
const JOB: u32 = 0x567F_3AC3; // green, with a $
const BANK: u32 = 0xEB34_0AEA;
const MISSION: u32 = 0x3010_C163;
const TRIES: u8 = 5;
/// Pointer to the icon styles, then their number (u16). One entry: hash, .., +0x10 parts, +0x14 room, +0x18 list of parts.
const STYLES_RVA: usize = 0x999_AA00;
const STYLE: usize = 0x28;
/// What a mission's "new invitation" look is based on. Its last part is the dot in the world, seen at any distance.
const INVITE: u32 = 0xC2B5_ED29;
const INVITE_PARTS: u32 = 9;
const DOT_RVA: usize = 0x619_A890;
/// The rule that gives a mission icon that look.
const INVITED: u32 = 0x3900_F5CF;

static JOBS: AtomicBool = AtomicBool::new(true);
static BANKS: AtomicBool = AtomicBool::new(true);
static MISSIONS: AtomicBool = AtomicBool::new(false);
static DOTS: AtomicBool = AtomicBool::new(true);
static LIST: AtomicBool = AtomicBool::new(false);
const SWITCHES: [(&str, &str, &str, bool, &AtomicBool); 5] = [
    ("jobs", "Side jobs only when close", "The green icons with a $.", true, &JOBS),
    ("banks", "Banks only when close", "The turquoise bank icon.", true, &BANKS),
    ("missions", "Missions only when close", "Mission icons too. Off keeps them on the edge of the radar.", false, &MISSIONS),
    ("dots", "No dot in the world for new missions", "The pink dot a mission invitation shows in the world, however far away it is. The icon on the map stays.", true, &DOTS),
    ("list", "Write the icon list to the log", "Once per switch-on. Only needed to find out about another icon.", false, &LIST),
];

unsafe extern "C" fn on_switch(user: usize, _id: ConfigId, value: bool) {
    if let Some(s) = SWITCHES.get(user) {
        s.4.store(value, Ordering::Relaxed);
    }
}

struct Icon {
    handle: u32,
    sprite_at: u64,
    range2: f32,
    flags: u32,
    rules: Vec<u32>,
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// The icon in one pool entry, if the entry is live and holds `handle`.
fn icon(entry: &[u8], handle: u32, read: &impl Fn(usize, &mut [u8]) -> bool) -> Option<Icon> {
    if u32_at(entry, 0x140) != handle || entry[0x14A] != 0 || entry[0x114] & 1 == 0 {
        return None;
    }
    let count = u32_at(entry, 0x44) as usize;
    if count == 0 || count > 16 {
        return None;
    }
    let mut raw = vec![0; count * 4];
    if !read(u64_at(entry, 0x48) as usize, &mut raw) {
        return None;
    }
    Some(Icon {
        handle,
        sprite_at: u64_at(entry, 0x128),
        range2: f32::from_bits(u32_at(entry, 0x10C)),
        flags: u32_at(entry, 0x114),
        rules: raw.chunks_exact(4).map(|c| u32_at(c, 0)).collect(),
    })
}

/// Every live icon, or nothing if the pool does not look as expected.
fn icons(pool_at: usize, read: &impl Fn(usize, &mut [u8]) -> bool) -> Option<Vec<Icon>> {
    let mut p = [0; 8];
    let mut head = [0; 0x38];
    if !read(pool_at, &mut p) || !read(u64_at(&p, 0) as usize, &mut head) {
        return None;
    }
    let (base, cap, mask) = (u64_at(&head, 0) as usize, u32_at(&head, 0xC) as usize, u32_at(&head, 0x30));
    if u32_at(&head, 8) as usize != STRIDE || cap == 0 || cap > 20_000 || mask == 0 {
        return None;
    }
    let mut flags = vec![0; cap * 4];
    if !read(u64_at(&head, 0x28) as usize, &mut flags) {
        return None;
    }
    let mut out = Vec::new();
    let mut entry = [0; STRIDE];
    for i in 0..cap {
        let f = u32_at(&flags, i * 4);
        if mask & !f != 0 || f >> 31 != 0 || !read(base + i * STRIDE, &mut entry) {
            continue;
        }
        out.extend(icon(&entry, (i as u32) << 8 | f >> 24, read));
    }
    Some(out)
}

/// Where the invitation look keeps its number of parts, if it looks as expected.
fn invite_at(base: usize, read: &impl Fn(usize, &mut [u8]) -> bool) -> Option<usize> {
    let mut head = [0; 10];
    if !read(base + STYLES_RVA, &mut head) {
        return None;
    }
    let (list, count) = (u64_at(&head, 0) as usize, usize::from(u16::from_le_bytes([head[8], head[9]])));
    let mut all = vec![0; count * STYLE];
    if list == 0 || count == 0 || !read(list, &mut all) {
        return None;
    }
    let i = all.chunks_exact(STYLE).position(|e| u32_at(e, 0) == INVITE)?;
    let e = &all[i * STYLE..][..STYLE];
    let (mut part, mut kind) = ([0; 8], [0; 8]);
    let fits = u32_at(e, 0x14) == INVITE_PARTS
        && [INVITE_PARTS, INVITE_PARTS - 1].contains(&u32_at(e, 0x10))
        && read(u64_at(e, 0x18) as usize + (INVITE_PARTS as usize - 1) * 8, &mut part)
        && read(u64_at(&part, 0) as usize, &mut kind)
        && u64_at(&kind, 0) as usize == base + DOT_RVA;
    fits.then_some(list + i * STYLE + 0x10)
}

fn wanted(rules: &[u32]) -> bool {
    rules.iter().any(|r| match *r {
        JOB => JOBS.load(Ordering::Relaxed),
        BANK => BANKS.load(Ordering::Relaxed),
        MISSION => MISSIONS.load(Ordering::Relaxed),
        _ => false,
    })
}

#[derive(Default)]
struct State {
    wait: f64,
    /// Icons the rule was put on, with the number of attempts.
    done: HashMap<u32, u8>,
    listed: bool,
    said: bool,
    dots_off: bool,
    dots_wait: f64,
    dots_said: bool,
    /// Icons that got their look before the dot was taken out or put back.
    redo: bool,
}

struct QuietRadar {
    host: Host,
    right_build: bool,
    state: Mutex<State>,
}

impl QuietRadar {
    fn rule(&self, native: u64, handle: u32) -> bool {
        // SAFETY: called from `tick`, on the script thread, with the native's own two arguments.
        unsafe { self.host.natives().call::<1>(native, &[u64::from(handle), u64::from(SHORT_RANGE)]) }
            .is_some_and(|r| r[0] & 0xFF != 0)
    }
}

impl QuietRadar {
    /// Leaves the dot out of the invitation look, or puts it back.
    fn dots(&self, s: &mut State, off: bool) {
        if !off && !s.dots_off {
            return;
        }
        let memory = self.host.memory();
        let read = |at: usize, out: &mut [u8]| memory.read(at, out);
        // Looked up again every time: a reload could have moved the list.
        let Some(at) = invite_at(self.host.title_base(), &read) else { return };
        let parts = INVITE_PARTS - u32::from(off);
        // The game loads the list again with a save, and the dot is back with it.
        let mut now = [0; 4];
        if !read(at, &mut now) {
            return;
        }
        if u32::from_le_bytes(now) == parts {
            s.dots_off = off;
            return;
        }
        let again = off && s.dots_off;
        // SAFETY: `invite_at` checked the entry; the list keeps its room, only its last part is skipped.
        if unsafe { memory.write(at, &parts.to_le_bytes()) } {
            s.dots_off = off;
            s.redo = true;
            self.host.log(LogLevel::Info, if again { "dot in the world for new missions: off again, the game had loaded it anew" } else if off { "dot in the world for new missions: off" } else { "dot in the world for new missions: on" });
        }
    }
}

impl NativeMod for QuietRadar {
    fn init(host: Host) -> Result<Self, String> {
        let right_build = host.title_timestamp() == BUILD_1021;
        if !right_build {
            host.log(LogLevel::Warn, "not game build 1.0.2.1: the radar stays as it is");
        }
        Ok(Self { host, right_build, state: Mutex::default() })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let cfg = host.config();
        for (i, (key, label, text, default, value)) in SWITCHES.iter().enumerate() {
            if let Some(id) = cfg.register_bool(key, label, text, *default, Some(on_switch), i) {
                value.store(cfg.get_bool(id), Ordering::Relaxed);
            }
        }
        Ok(())
    }

    fn tick(&self, _frame: u32, dt: f64, player_ready: bool) {
        let Ok(mut s) = self.state.lock() else { return };
        s.wait -= dt;
        s.dots_wait -= dt;
        if self.right_build && s.dots_wait <= 0.0 {
            s.dots_wait = 1.0;
            self.dots(&mut s, DOTS.load(Ordering::Relaxed));
            if player_ready && DOTS.load(Ordering::Relaxed) && !s.dots_off && !s.dots_said {
                s.dots_said = true;
                self.host.log(LogLevel::Warn, "the look of new missions is not as expected: their dot stays");
            }
        }
        if !self.right_build || !player_ready || s.wait > 0.0 {
            return;
        }
        s.wait = 1.0;
        let memory = self.host.memory();
        let read = |at: usize, out: &mut [u8]| memory.read(at, out);
        let Some(all) = icons(self.host.title_base() + POOL_RVA, &read) else {
            if !s.said {
                s.said = true;
                self.host.log(LogLevel::Warn, "the icon list cannot be read");
            }
            return;
        };
        if LIST.load(Ordering::Relaxed) != s.listed {
            s.listed = !s.listed;
            for i in all.iter().filter(|i| s.listed && i.flags & 0x80 != 0 && !(0.0..1e6).contains(&i.range2)) {
                let mut b = [0; 4];
                let sprite = if read(i.sprite_at as usize + 8, &mut b) { u32_at(&b, 0) } else { 0 };
                self.host.log(LogLevel::Info, &format!("icon {:06X} sprite {sprite:08X} flags {:08X} rules {:08X?}", i.handle, i.flags, i.rules));
            }
        }
        if std::mem::take(&mut s.redo) {
            // Any change of its rules makes the title build an icon's look again.
            for i in all.iter().filter(|i| i.rules.contains(&INVITED) && !i.rules.contains(&SHORT_RANGE)) {
                if self.rule(ADD_MODIFIER, i.handle) {
                    self.rule(REMOVE_MODIFIER, i.handle);
                }
            }
        }
        s.done.retain(|h, _| all.iter().any(|i| i.handle == *h));
        let (mut on, mut off) = (0, 0);
        for i in &all {
            let has = i.rules.contains(&SHORT_RANGE);
            let tries = s.done.get(&i.handle).copied();
            if wanted(&i.rules) {
                if !has && tries.unwrap_or(0) < TRIES && self.rule(ADD_MODIFIER, i.handle) {
                    s.done.insert(i.handle, tries.unwrap_or(0) + 1);
                    on += 1;
                }
            } else if tries.is_some() {
                if has {
                    self.rule(REMOVE_MODIFIER, i.handle);
                    off += 1;
                }
                s.done.remove(&i.handle);
            }
        }
        if on + off > 0 {
            self.host.log(LogLevel::Info, &format!("short range: {on} icons on, {off} off"));
        }
    }

    fn shutdown(&self) {
        if let Ok(mut s) = self.state.lock() {
            self.dots(&mut s, false);
        }
    }
}

declare_mod!(QuietRadar);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_is_read_and_only_jobs_and_banks_are_picked() {
        let rules: Vec<Vec<u32>> = vec![vec![JOB, 1], vec![MISSION, 2], vec![BANK], vec![7], vec![JOB]];
        let lists: Vec<Vec<u8>> = rules.iter().map(|r| r.iter().flat_map(|v| v.to_le_bytes()).collect()).collect();
        let mut entries = vec![0u8; STRIDE * 6];
        let mut flags = vec![0u8; 24];
        for (i, l) in lists.iter().enumerate() {
            let e = &mut entries[i * STRIDE..][..STRIDE];
            e[0x44..0x48].copy_from_slice(&(rules[i].len() as u32).to_le_bytes());
            e[0x48..0x50].copy_from_slice(&(l.as_ptr() as u64).to_le_bytes());
            e[0x114] = 0x83;
            e[0x140..0x144].copy_from_slice(&((i as u32) << 8 | 1).to_le_bytes());
            flags[i * 4..][..4].copy_from_slice(&0x01FF_FFFFu32.to_le_bytes());
        }
        entries[4 * STRIDE + 0x14A] = 1; // removed
        let mut head = vec![0u8; 0x38];
        head[0..8].copy_from_slice(&(entries.as_ptr() as u64).to_le_bytes());
        head[8..12].copy_from_slice(&(STRIDE as u32).to_le_bytes());
        head[12..16].copy_from_slice(&6u32.to_le_bytes());
        head[0x28..0x30].copy_from_slice(&(flags.as_ptr() as u64).to_le_bytes());
        head[0x30..0x34].copy_from_slice(&0x00FF_FFFFu32.to_le_bytes());
        let pool = (head.as_ptr() as u64).to_le_bytes();
        // SAFETY: every address handed out above belongs to a live buffer of the size read.
        let read = |at: usize, out: &mut [u8]| unsafe {
            std::ptr::copy_nonoverlapping(at as *const u8, out.as_mut_ptr(), out.len());
            true
        };
        let all = icons(pool.as_ptr() as usize, &read).unwrap();
        assert_eq!(all.iter().map(|i| i.handle).collect::<Vec<_>>(), [1, 0x101, 0x201, 0x301]);
        assert_eq!(all.iter().map(|i| wanted(&i.rules)).collect::<Vec<_>>(), [true, false, true, false]);
        head[8] = 0;
        assert!(icons(pool.as_ptr() as usize, &read).is_none());
    }

    #[test]
    fn invitation_look_is_found_only_as_expected() {
        const BASE: usize = 0x1_4000_0000;
        let mut mem: HashMap<usize, u8> = HashMap::new();
        let mut put = |at: usize, b: &[u8]| b.iter().enumerate().for_each(|(i, v)| drop(mem.insert(at + i, *v)));
        put(BASE + STYLES_RVA, &0x1000u64.to_le_bytes());
        put(BASE + STYLES_RVA + 8, &2u16.to_le_bytes());
        put(0x1000, &[0; STYLE * 2]);
        put(0x1000 + STYLE, &INVITE.to_le_bytes());
        put(0x1000 + STYLE + 0x10, &9u32.to_le_bytes());
        put(0x1000 + STYLE + 0x14, &9u32.to_le_bytes());
        put(0x1000 + STYLE + 0x18, &0x2000u64.to_le_bytes());
        put(0x2000 + 64, &0x3000u64.to_le_bytes());
        put(0x3000, &((BASE + DOT_RVA) as u64).to_le_bytes());
        let find = |mem: &HashMap<usize, u8>| {
            invite_at(BASE, &|at: usize, out: &mut [u8]| {
                out.iter_mut().enumerate().all(|(i, o)| mem.get(&(at + i)).map(|v| *o = *v).is_some())
            })
        };
        let count = 0x1000 + STYLE + 0x10;
        assert_eq!(find(&mem), Some(count));
        mem.insert(count, 8); // already taken out
        assert_eq!(find(&mem), Some(count));
        mem.insert(count, 7);
        assert_eq!(find(&mem), None);
        mem.insert(count, 9);
        mem.insert(0x3000, 0); // another kind of part
        assert_eq!(find(&mem), None);
    }
}
