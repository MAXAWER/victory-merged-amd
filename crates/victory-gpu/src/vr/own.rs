//! (Local) The title's own camera, put on the character's head.
//!
//! A view moved on its way to the card leaves the title drawing for a
//! camera that stands elsewhere: what that camera cannot see is not drawn
//! at all, and the water is laid out by it. So the camera is changed where
//! the title sets it.
//!
//! The title (build 1.0.2.1) sets a view's camera in one function, 0x875d90
//! bytes into its image: `rcx` the view, `rdx` the camera's matrix (four
//! rows of four floats: right, up, back, place; the place is counted from
//! its grid cell's corner, and its fourth float holds the cell as two 16-bit
//! numbers, which are left alone). From it the function makes the view's
//! matrix and everything after. A breakpoint on the function's first
//! instruction ([`super::trap`]) hands us the matrix before the title reads
//! it: the main view's (the one call that returns to 0x8752f1) is made the
//! head's, and the title goes on with that: what is in view, the shadows'
//! fit, all are the head's. Nothing of the title's code is changed.
//!
//! **Where the head is** is the title's own word: its camera that follows
//! the character keeps the place of what it follows and, for a character on
//! foot, the place of the character's head (both at the same addresses every
//! run). The camera is put there, a little ahead of the head's middle (the
//! eyes). Nothing is worked out from where the title's camera happens to
//! stand: that camera comes nearer and goes farther as the title likes.
//! When the title follows something else (the character is in a vehicle),
//! no head is there, and the title's camera is left as it is.
//!
//! **Where it looks**: with no headset, where the title's own camera looks
//! (the right stick turns and tilts it as ever). With a headset: the head's
//! own turn, from a level frame that looks where the title's camera looks:
//! the right stick turns the world round the player, and the title's map and
//! what "forward" is for the left stick stay true to what is seen.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

use super::math::M34;

/// Where the function that sets a view's camera begins, from the title's
/// image's start, and its first bytes (another build has other code there:
/// then nothing is done).
const SET_CAMERA: usize = 0x87_5d90;
const BEGINS: [u8; 16] = [0x56, 0x48, 0x81, 0xec, 0xa0, 0x00, 0x00, 0x00, 0xc5, 0x78, 0x29, 0x9c, 0x24, 0x90, 0x00, 0x00];
/// Where the call that sets the main view's camera returns to.
const MAIN_CALL: usize = 0x87_52f1;
/// What the title's camera that follows the character keeps of it: a
/// pointer to what it follows (the character when on foot; the vehicle it is
/// in), whose own matrix stands 0x40 bytes in (rows right, ahead, up, then
/// its place from the grid cell's corner with the cell in the fourth float:
/// a character's is at its hips, and stands upright); and a place of its
/// own that goes after the character's head, softly (at the head when the
/// character stands still; somewhere else when a vehicle is followed).
const FOLLOWED: usize = 0xe_009b_c6a0;
const HEAD: usize = 0xe_009c_1ae0;
/// The kind of thing a character is: where its table of functions stands
/// in the title's image (the first eight bytes of the character point
/// there; a vehicle's point elsewhere).
const CHARACTER: usize = 0x62f_7170;
/// A standing character's neck (where the head turns) from its hips: ahead
/// and up, metres; and the eyes from the neck with the head held straight
/// (`VICTORY_VR_FP_EYES=<ahead>,<up>` moves the eyes).
const NECK: [f32; 2] = [0.06, 0.60];
const EYES: [f32; 2] = [0.11, 0.13];
/// How far a headset's eyes go from the character's own: to any side, up
/// and down, metres.
const REACH: [f32; 3] = [0.06, 0.05, 0.35];
/// A grid cell's side, metres.
const CELL: f32 = 32.0;
/// The breakpoint is set.
static SET: AtomicBool = AtomicBool::new(false);
static FRAMES: AtomicU32 = AtomicU32::new(0);
/// The frame's main view (the title's object), once a call for it was seen;
/// cameras made the head's, and calls with no head to be found, since the
/// last word of it.
static MAIN: AtomicUsize = AtomicUsize::new(0);
static MADE: AtomicU32 = AtomicU32::new(0);
/// Calls for the main view whose camera is not the one that follows the
/// character (a scene of the title's own), since the last word of it.
static SCENE: AtomicU32 = AtomicU32::new(0);

static ON_HEAD: AtomicBool = AtomicBool::new(false);
static NO_HEAD: AtomicU32 = AtomicU32::new(0);
/// The last heads the title's camera was made, by where the camera then
/// looked back along (the world's axes): a frame of the title is shown in
/// the headset where the head was that it was drawn for.
static HEADS: Mutex<Vec<([f32; 3], M34)>> = Mutex::new(Vec::new());

/// For the log (a breakpoint's handler writes none itself): the head from
/// the hips as last found, and the main view's own numbers 0x6d0 bytes in
/// (its nearest and farthest depth, its height in degrees...), once.
static HEAD_SEEN: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static VIEW_NUMBERS: [AtomicU32; 12] = [const { AtomicU32::new(0) }; 12];
static VIEW_NOTED: AtomicU64 = AtomicU64::new(0);

/// The main view's camera as the title last handed it in: its place (the
/// three floats; the grid cell is apart) and the way it looks back along;
/// then its rows right and up.
static INPUT: [AtomicU32; 12] = [const { AtomicU32::new(0) }; 12];

pub(super) fn input() -> Option<([f32; 3], [f32; 3])> {
    let v: [f32; 6] = std::array::from_fn(|k| f32::from_bits(INPUT[k].load(Relaxed)));
    (MAIN.load(Relaxed) != 0).then_some(([v[0], v[1], v[2]], [v[3], v[4], v[5]]))
}

/// The rows (right, up, back) of the title's camera as last handed in.
fn rows_in() -> Option<[[f32; 3]; 3]> {
    let v: [f32; 12] = std::array::from_fn(|k| f32::from_bits(INPUT[k].load(Relaxed)));
    (MAIN.load(Relaxed) != 0).then_some([[v[6], v[7], v[8]], [v[9], v[10], v[11]], [v[3], v[4], v[5]]])
}

/// The main view's object (the title's), 0 while none is known.
pub(super) fn main_view() -> usize {
    MAIN.load(Relaxed)
}

/// The title's own lens, asked for (`VICTORY_VR_FP_LENS=<nearest depth,
/// metres>[,<height, degrees>]`, or a file `lens` in the probe's folder; 0:
/// the title's own). The title's camera hands its frame on with its lens
/// in it (the height in degrees 0x20 bytes after the place, the nearest
/// depth right after that); the first whole frame stands at the same
/// address every run. A trap on its nearest depth (the title writes the
/// degrees, then that) puts ours over the title's right after each write:
/// the title makes its projection from them, and what it decides by its
/// camera follows.
///
/// Where nothing is said: nothing nearer than 17 cm is drawn (the eyes
/// stand in the character's own head, and a head that looks up or aside
/// would see its cap and hair from within), and with a headset the frame is
/// 110 degrees high (the title's own 50 would be a window in the view).
static LENS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static LENS_SAID: AtomicBool = AtomicBool::new(false);
/// Where the frame's degrees are kept (a file `lens_at` in the probe's
/// folder says another place), and where the trap stands now.
static LENS_PLACE: AtomicUsize = AtomicUsize::new(0xe_009b_c3f0);
static LENS_AT: AtomicUsize = AtomicUsize::new(0);

pub(super) fn lens(near: f32, degrees: f32) {
    LENS_SAID.store(true, Relaxed);
    LENS[0].store(near.clamp(0.0, 1.0).to_bits(), Relaxed);
    LENS[1].store(if degrees > 0.0 { degrees.clamp(20.0, 140.0) } else { 0.0 }.to_bits(), Relaxed);
    tracing::info!(near, degrees, "the headset mode: the title's own lens is asked for");
}

pub(super) fn lens_place(at: usize) {
    LENS_PLACE.store(at, Relaxed);
}

/// The lens now: the nearest depth and the degrees (0: the title's own).
fn lens_now() -> (f32, f32) {
    if LENS_SAID.load(Relaxed) {
        (f32::from_bits(LENS[0].load(Relaxed)), f32::from_bits(LENS[1].load(Relaxed)))
    } else {
        (0.17, if super::camera::headset() { fitted().map_or(110.0, |(degrees, _)| degrees) } else { 0.0 })
    }
}

/// The title's frame fitted to the headset's own view (`VICTORY_VR_FIT`, on
/// unless `=0`): as high as the eyes see and `VICTORY_VR_FIT_UP` degrees
/// over (3) each way, and as wide as the two eyes see together and
/// `VICTORY_VR_FIT_SIDE` degrees over (8: the head turns while a frame is
/// on its way). Its height in degrees, and its shape (wide over high).
///
/// The title's own frame is 16:9 whatever is asked of it, so a frame of
/// another shape is drawn squeezed into it and shown unsqueezed: with 110
/// degrees high at 16:9 it spanned 137 degrees across, half of them never
/// in sight; at a headset's 120 the same 1920 pixels across stand half as
/// dense again in every degree.
fn fitted() -> Option<(f32, f32)> {
    static ASKED: std::sync::OnceLock<Option<(f32, f32)>> = std::sync::OnceLock::new();
    let (side, up) = (*ASKED.get_or_init(|| {
        std::env::var_os("VICTORY_VR_FIT").is_none_or(|v| v != "0").then(|| {
            (super::number("VICTORY_VR_FIT_SIDE", 8.0).clamp(0.0, 30.0).to_radians(), super::number("VICTORY_VR_FIT_UP", 3.0).clamp(0.0, 30.0).to_radians())
        })
    }))?;
    fit(super::eyes_seen()?, side, up)
}

/// The height in degrees and the shape of a frame that holds both eyes'
/// views (tangents left, right, top, bottom each) and `side` and `up`
/// radians more each way; none for views that make no sense.
fn fit(eyes: [[f32; 4]; 2], side: f32, up: f32) -> Option<(f32, f32)> {
    let wide = eyes.iter().flat_map(|e| [e[0].abs(), e[1].abs()]).fold(0.0f32, f32::max);
    let high = eyes.iter().flat_map(|e| [e[2].abs(), e[3].abs()]).fold(0.0f32, f32::max);
    if !(0.3..6.0).contains(&wide) || !(0.3..6.0).contains(&high) {
        return None;
    }
    let across = (wide.atan() + side).min(80f32.to_radians()).tan();
    let down = (high.atan() + up).min(65f32.to_radians()).tan();
    let degrees = (2.0 * down.atan()).to_degrees().clamp(70.0, 130.0);
    let shape = (across / (degrees / 2.0).to_radians().tan()).clamp(0.8, 2.4);
    Some((degrees, shape))
}

/// The title's screen shape (wide over high), a global of its own that it
/// sets when the picture's size changes and copies into the main view's
/// camera every frame (the function at [`SHAPE_COPIED`] reads it there, an
/// `vmovss xmm0, [rip+...]` whose bytes are [`SHAPE_READ`]): made the
/// fitted frame's while first person is on, and put back after. Bits of the
/// title's own while ours stands there (0: none of ours).
const SHAPE_COPIED: usize = 0x87_5aa0;
const SHAPE_READ: [u8; 8] = [0xc5, 0xfa, 0x10, 0x05, 0xb8, 0xde, 0x0c, 0x0a];
static SHAPE_WAS: AtomicU32 = AtomicU32::new(0);

fn keep_shape(on: bool) {
    let (base, size) = crate::port_descriptors::title_image();
    if base == 0 || size < SHAPE_COPIED + 8 {
        return;
    }
    // SAFETY: eight bytes of the title's image, which stays mapped.
    if unsafe { std::slice::from_raw_parts((base + SHAPE_COPIED) as *const u8, 8) } != SHAPE_READ {
        return;
    }
    let at = base + SHAPE_COPIED + 8 + 0x0a0c_deb8;
    if !super::hunt::writable(at) {
        return;
    }
    let p = at as *mut f32;
    let wanted = if on && super::camera::headset() { fitted().map(|(_, shape)| shape) } else { None };
    // SAFETY: four bytes of the title's own data that may be written.
    let now = unsafe { p.read_volatile() };
    match wanted {
        Some(shape) => {
            if SHAPE_WAS.load(Relaxed) == 0 {
                if !(1.0..3.0).contains(&now) {
                    return;
                }
                SHAPE_WAS.store(now.to_bits(), Relaxed);
                tracing::info!(title_s = now, ours = shape, lens = ?lens_now(), "the headset mode: the title's frame is fitted to the headset's view (its screen shape and height)");
            }
            if (now - shape).abs() > 1e-4 {
                // SAFETY: as above.
                unsafe { p.write_volatile(shape) };
            }
        }
        None => {
            let was = SHAPE_WAS.swap(0, Relaxed);
            if was != 0 {
                // Put back (unless the title has set another since: the picture's size changed).
                let ours = fitted().map(|(_, shape)| shape);
                if ours.is_none_or(|shape| (now - shape).abs() < 1e-3) {
                    // SAFETY: as above.
                    unsafe { p.write_volatile(f32::from_bits(was)) };
                }
            }
        }
    }
}

/// The trap is where it has to be: on the frame's degrees while a lens is
/// asked for, first person is on and a lens stands there; nowhere
/// otherwise. Whether it was moved.
fn keep_lens(on: bool) -> bool {
    let place = LENS_PLACE.load(Relaxed);
    let (near, degrees) = lens_now();
    let there = on && (near > 0.0 || degrees > 0.0) && (LENS_AT.load(Relaxed) == place + 4 || super::hunt::placed(place).is_some_and(|(v, _)| (20.0..=140.0).contains(&v[0]) && (0.005..=1.0).contains(&v[1])));
    let at = if there { place + 4 } else { 0 };
    if LENS_AT.swap(at, Relaxed) == at {
        return false;
    }
    super::trap::set(1, at, Some(on_lens));
    tracing::info!(at = format_args!("{at:#x}"), "the headset mode: the title's own lens is held where its camera hands it on");
    true
}

fn on_lens(_k: usize, at: usize, _r: &mut super::trap::CONTEXT) {
    if !super::camera::on() || LENS_AT.load(Relaxed) != at {
        return;
    }
    let (near, degrees) = lens_now();
    // SAFETY: the frame's lens, written by the title an instruction ago:
    // the nearest depth here, the degrees before it.
    unsafe {
        if degrees > 0.0 {
            ((at - 4) as *mut f32).write_unaligned(degrees);
        }
        if near > 0.0 {
            (at as *mut f32).write_unaligned(near);
        }
    }
}

/// Bits of what the title's camera follows are held (a file `hold` in the
/// probe's folder: `<hex offset>:<hex bits>` of one byte, the bits held
/// set, or with a `-` before the bits held clear; nothing: none are): a
/// trap on the byte puts them right after each write of the title's. For
/// looking at what the title hides the character with when its camera
/// stands inside it (0x98 bytes into the character: who may see it, a bit
/// for each part of the title that has a say, the camera's the second; 0x90:
/// how solid it is drawn).
static HELD: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];

pub(super) fn hold_bits(offset: usize, bits: u8, clear: bool) {
    let it = followed();
    let at = if bits != 0 && it != 0 { it + offset } else { 0 };
    HELD[0].store(at, Relaxed);
    HELD[1].store(usize::from(bits), Relaxed);
    HELD[2].store(usize::from(clear), Relaxed);
    super::trap::set(2, at, Some(on_held));
    let armed = super::trap::arm();
    tracing::info!(at = format_args!("{at:#x}"), bits, clear, armed, "the headset mode: bits of what the title's camera follows are held");
}

fn on_held(_k: usize, _at: usize, _r: &mut super::trap::CONTEXT) {
    let (at, bits, clear) = (HELD[0].load(Relaxed), HELD[1].load(Relaxed) as u8, HELD[2].load(Relaxed) != 0);
    if at != 0 {
        // SAFETY: a byte of the title's object, which the title writes.
        unsafe {
            let p = at as *mut u8;
            let was = p.read_volatile();
            let now = if clear { was & !bits } else { was | bits };
            if now != was {
                p.write_volatile(now);
            }
        }
    }
}

/// How far ahead of the eyes (level, where the camera made looks) a camera
/// of the title's taken over upstream is put, metres (bits of an `f32`: a
/// quarter of a metre; a file `ahead` in the probe's folder says another).
/// The title hides the character when its own camera stands inside it;
/// from a quarter of a metre ahead of the eyes it does not. What the title
/// lays out by that camera is that much off for the view (the character's
/// hair goes a quarter of a metre back, behind the eyes, where it is not
/// seen; the water is as good as right).
static UPSTREAM_AHEAD: AtomicU32 = AtomicU32::new(0x3e80_0000);

/// The frame the title's camera hands on (its place: three floats and the
/// cell; the rows right, ahead and up stand before it, the lens after it),
/// at the same address every run, with a copy of it 0xb0 bytes on. Its
/// place is taken over by itself while both hold one place near where the
/// view's camera is set. (The camera's own places further upstream are let
/// be: it works its next frame out from them, and with ours there it soon
/// stands under the character and looks at the sky.)
const UPSTREAM: usize = 0xe_009b_c3d0;
/// Whether the places taken over upstream were said by hand (a file
/// `try_frame`): then none is taken by itself.
static BY_HAND: AtomicBool = AtomicBool::new(false);

pub(super) fn by_hand(places: &[(usize, bool)]) {
    BY_HAND.store(true, Relaxed);
    take_frames(places);
}

/// The title's camera upstream is taken over if it is there, and let go if
/// it is not (or first person is off). Whether anything changed.
fn keep_upstream(on: bool) -> bool {
    if BY_HAND.load(Relaxed) {
        return false;
    }
    if one_camera() {
        return keep_whole(on);
    }
    let there = on
        && input().is_some_and(|(near, _)| {
            let (Some((a, cell)), Some((b, twin))) = (super::hunt::placed(UPSTREAM), super::hunt::placed(UPSTREAM + 0xb0)) else {
                return false;
            };
            cell == twin && (0..3).all(|k| (a[k] - b[k]).abs() < 0.5 && (a[k] - near[k]).abs() < 15.0)
        });
    // Let go only after it has been away for a second, and not in a vehicle
    // (the camera that follows the character on foot stands idle there):
    // every change goes over all the title's threads.
    static AWAY: AtomicU32 = AtomicU32::new(0);
    let there = there && followed_character() != 0;
    let away = if there { 0 } else { AWAY.fetch_add(1, Relaxed) + 1 };
    if there {
        AWAY.store(0, Relaxed);
    }
    let taken = FRAME_AT[0].load(Relaxed) != 0;
    let wanted = if there || (taken && away < 30 && on) { UPSTREAM } else { 0 };
    if FRAME_AT[0].load(Relaxed) == wanted {
        return false;
    }
    FRAME_AT[0].store(wanted, Relaxed);
    FRAME_PLACE[0].store(true, Relaxed);
    *FRAME_OURS[0].lock().unwrap_or_else(|e| e.into_inner()) = (None, None);
    super::trap::set(0, if wanted == 0 { 0 } else { wanted + 8 }, Some(on_frame));
    tracing::info!(at = format_args!("{wanted:#x}"), "the headset mode: the title's camera upstream of the view is taken over by itself");
    true
}

pub(super) fn upstream_ahead(by: f32) {
    UPSTREAM_AHEAD.store(by.to_bits(), Relaxed);
}

/// Whether the title's own camera is taken where the title sets it.
pub(super) fn active() -> bool {
    SET.load(Relaxed) && (MAIN.load(Relaxed) != 0 || one_camera()) && super::camera::on()
}

/// One camera (`VICTORY_VR_ONE_CAMERA=1`): the title's own frame that its
/// camera hands on for everything downstream (0xb0 bytes after the first:
/// the view's camera, what is in view at all, hair, water are made from it)
/// is made the head's whole, on foot and in a vehicle alike; the camera
/// that goes round the character upstream of it stays the title's own, and
/// the view's camera is taken as it comes. The title lets a character go
/// whose camera stands inside it: it is kept solid.
pub(super) fn one_camera() -> bool {
    static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| std::env::var_os("VICTORY_VR_ONE_CAMERA").is_some_and(|v| v == "1"))
}

/// The frame that one camera takes.
const HANDED_ON: usize = UPSTREAM + 0xb0;

/// One camera's frame is taken while first person is on and the frame is
/// there, and the character kept solid. Whether anything changed.
fn keep_whole(on: bool) -> bool {
    let wanted = if on && super::hunt::placed(HANDED_ON).is_some() { HANDED_ON } else { 0 };
    let mut changed = false;
    if FRAME_AT[0].load(Relaxed) != wanted {
        FRAME_AT[0].store(wanted, Relaxed);
        FRAME_PLACE[0].store(false, Relaxed);
        *FRAME_OURS[0].lock().unwrap_or_else(|e| e.into_inner()) = (None, None);
        super::trap::set(0, if wanted == 0 { 0 } else { wanted + 8 }, Some(on_frame));
        tracing::info!(at = format_args!("{wanted:#x}"), "the headset mode: one camera: the frame the title's camera hands on is the head's");
        changed = true;
    }
    changed | keep_solid(wanted != 0)
}

/// The character the eyes stand in is kept solid: a trap on how solid it
/// is drawn (a byte 0x90 into it; the title takes it down to nothing when
/// its camera comes inside the character, then takes the character out of
/// what is seen: a bit eight bytes on) puts it whole again after each
/// write of the title's, while the view is the head's.
static SOLID: AtomicUsize = AtomicUsize::new(0);

fn keep_solid(on: bool) -> bool {
    let it = if on {
        let on_foot = followed_character();
        if on_foot != 0 { on_foot } else { super::arms::character() }
    } else {
        0
    };
    // The trap stands on who may see it (0x98 bytes in: its bit 2 the
    // title clears when it lets the character go; written once on a change,
    // so set by hand too as the trap is put there). How solid it is drawn
    // (0x90 in) is the fade table's, whose applier writes 255 meanwhile
    // ([`keep_opaque`]).
    let at = if it != 0 && std::env::var_os("VICTORY_VR_SOLID").is_none_or(|v| v != "0") { it + 0x98 } else { 0 };
    if SOLID.swap(at, Relaxed) == at {
        return false;
    }
    super::trap::set(3, at, Some(on_solid));
    if at != 0 {
        on_solid(3, at, &mut unsafe { std::mem::zeroed() });
    }
    tracing::info!(at = format_args!("{at:#x}"), "the headset mode: one camera: the character the eyes stand in is kept seen");
    true
}

fn on_solid(_k: usize, _at: usize, _r: &mut super::trap::CONTEXT) {
    let at = SOLID.load(Relaxed);
    if at == 0 || !super::camera::on() || !(super::camera::ours() || on_head()) {
        return;
    }
    // Still a character (what stood there may be gone, and the memory another thing's).
    if super::hunt::pointer(at - 0x98) != Some(crate::port_descriptors::title_image().0 + CHARACTER) {
        return;
    }
    // SAFETY: bytes of the title's character, which the title has just written.
    unsafe {
        let seen = at as *mut u8;
        let was = seen.read_volatile();
        if was & 2 == 0 {
            seen.write_volatile(was | 2);
        }
        let solid = (at - 8) as *mut u8;
        if solid.read_volatile() != 0xff {
            solid.write_volatile(0xff);
        }
    }
}

/// The title's fade table's applier (+0x5459430: each frame it writes every
/// faded thing's alpha, 0x90 bytes in, from the table) writes 255 instead
/// while the view is the head's: its `mov al, [rsi+8]` made `mov al, 0xff;
/// nop`, the eight bytes from +0x54596e8 swapped in one store (no branch
/// lands inside them, the instructions' bounds stay). Read in the title's
/// code: the title puts the character it follows into that table when its
/// camera comes into it, and fades it to nothing (runs one1, vrb1).
/// Everything else the table fades shows solid meanwhile (a fade in after
/// a spawn, a timed despawn); the table itself is left alone, so all of it
/// fades again as soon as the bytes are put back.
const OPAQUE_AT: usize = 0x545_96e8;
const OPAQUE_WAS: [u8; 8] = [0x74, 0x13, 0x8a, 0x46, 0x08, 0x88, 0x81, 0x90];
const OPAQUE_NOW: [u8; 8] = [0x74, 0x13, 0xb0, 0xff, 0x90, 0x88, 0x81, 0x90];
static OPAQUE: AtomicBool = AtomicBool::new(false);

fn keep_opaque(on: bool) {
    let on = on && std::env::var_os("VICTORY_VR_OPAQUE").is_none_or(|v| v != "0");
    if OPAQUE.load(Relaxed) == on {
        return;
    }
    let (base, size) = crate::port_descriptors::title_image();
    if base == 0 || size < OPAQUE_AT + 8 {
        return;
    }
    let done = if on { super::trap::swap_code(base + OPAQUE_AT, OPAQUE_WAS, OPAQUE_NOW) } else { super::trap::swap_code(base + OPAQUE_AT, OPAQUE_NOW, OPAQUE_WAS) };
    OPAQUE.store(on, Relaxed);
    tracing::info!(on, done, "the headset mode: the title's fades drawn solid while the view is the head's");
}

/// The head the title's camera was made for a frame whose view looks back
/// along `back`.
///
/// The nearest of the last heads by that way, within five degrees: the
/// title's view is made from the camera we hand it, but not always to the
/// last bit (with one camera it goes through the title's own steps; asked
/// to agree to 0.0002 in every number, no frame was ever found the head's,
/// and every frame was shown as a scene of the title's own: run vrb1).
pub(super) fn head_for(back: [f32; 3]) -> Option<M34> {
    let heads = HEADS.lock().unwrap_or_else(|e| e.into_inner());
    let best = nearest_head(&heads, back);
    match best {
        Some((dot, head)) if dot > HEAD_MATCH => {
            HEAD_MATCHES[0].fetch_add(1, Relaxed);
            Some(head)
        }
        other => {
            HEAD_MATCHES[1].fetch_add(1, Relaxed);
            HEAD_MISS.store(other.map_or(-2.0f32, |(dot, _)| dot).to_bits(), Relaxed);
            None
        }
    }
}

/// The cosine of the most a frame's view may look away from the way its
/// head's camera was made and still be that head's (five degrees).
const HEAD_MATCH: f32 = 0.996_2;
/// Frames found the head's and not, since the last word of it; the nearest
/// a frame not found came (a cosine).
static HEAD_MATCHES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static HEAD_MISS: AtomicU32 = AtomicU32::new(0);

/// The head whose camera looked back along the way nearest `back` (the
/// latest of equals), and how near (a cosine).
fn nearest_head(heads: &[([f32; 3], M34)], back: [f32; 3]) -> Option<(f32, M34)> {
    let mut best: Option<(f32, M34)> = None;
    for (b, head) in heads.iter().rev() {
        let dot: f32 = (0..3).map(|k| b[k] * back[k]).sum();
        if dot.is_finite() && best.is_none_or(|(d, _)| dot > d) {
            best = Some((dot, *head));
        }
    }
    best
}

fn eyes() -> [f32; 2] {
    static ASKED: std::sync::OnceLock<[f32; 2]> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| {
        let v: Vec<f32> = std::env::var("VICTORY_VR_FP_EYES").unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).collect();
        if v.len() == 2 { [v[0].clamp(-0.5, 0.5), v[1].clamp(-0.5, 0.5)] } else { EYES }
    })
}

/// Once a frame of the title: the breakpoint is kept on every thread while
/// first person is on, and taken off when it is not.
pub(super) fn keep() {
    for line in CAMERAS.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        tracing::info!("the headset mode: the title's cameras: {line}");
    }
    let wanted = super::camera::on();
    keep_shape(wanted);
    keep_opaque(wanted && on_head());
    let (base, size) = crate::port_descriptors::title_image();
    if base == 0 || size < SET_CAMERA + 16 {
        return;
    }
    let at = base + SET_CAMERA;
    if wanted && !SET.load(Relaxed) {
        // SAFETY: sixteen bytes of the title's image, which stays mapped.
        let there = unsafe { std::slice::from_raw_parts(at as *const u8, 16) };
        if there != BEGINS {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!("the headset mode: this build of the title sets its camera elsewhere; there is no first person for it"));
            return;
        }
        static LENS_ASKED: std::sync::Once = std::sync::Once::new();
        LENS_ASKED.call_once(|| {
            let v: Vec<f32> = std::env::var("VICTORY_VR_FP_LENS").unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).collect();
            if !v.is_empty() {
                lens(v[0], v.get(1).copied().unwrap_or(0.0));
            }
        });
        // (One camera takes the frame upstream whole: the view's camera
        // then comes as it has to be, and its place is the solidity's.)
        if !one_camera() {
            super::trap::set_run(3, at, Some(on_set_camera));
        }
        let armed = super::trap::arm();
        SET.store(true, Relaxed);
        tracing::info!(armed, "the headset mode: the title's own camera is taken over where the title sets it");
    } else if !wanted && SET.load(Relaxed) {
        if !BY_HAND.load(Relaxed) {
            keep_upstream(false);
        }
        keep_lens(false);
        SOLID.store(0, Relaxed);
        super::trap::set(3, 0, None);
        super::trap::arm();
        SET.store(false, Relaxed);
        MAIN.store(0, Relaxed);
    } else if wanted && (keep_upstream(true) | keep_lens(true)) {
        super::trap::arm();
    } else if wanted && FRAMES.fetch_add(1, Relaxed) % 90 == 89 {
        // Threads made since take the breakpoint too.
        super::trap::arm();
        let (made, none, scene) = (MADE.swap(0, Relaxed), NO_HEAD.swap(0, Relaxed), SCENE.swap(0, Relaxed));
        ON_HEAD.store(made > 0, Relaxed);
        static WAS: AtomicU32 = AtomicU32::new(u32::MAX);
        let state = if made > 0 { 2 } else if scene > 0 { 3 } else { u32::from(none > 0) };
        if WAS.swap(state, Relaxed) != state {
            let head: [f32; 3] = std::array::from_fn(|k| f32::from_bits(HEAD_SEEN[k].load(Relaxed)));
            match state {
                2 => tracing::info!(head_from_hips = ?head, "the headset mode: the title's camera is on the character's head"),
                1 => tracing::info!("the headset mode: the title follows no character on foot now; its camera is left as it is"),
                3 => tracing::info!("the headset mode: a scene of the title's own (its camera is not the one that follows the character); its camera is left as it is"),
                _ => tracing::warn!("the headset mode: the title has not set its main view's camera for ninety frames"),
            }
        }
        if one_camera() {
            let at = SOLID.load(Relaxed);
            let (writes, from) = super::trap::hits(3);
            tracing::info!(
                at = format_args!("{at:#x}"),
                solid = format_args!("{:x?}", super::hunt::pointer(at)),
                seen = format_args!("{:x?}", super::hunt::pointer(at + 8)),
                writes,
                from = format_args!("title+{:#x}", from.wrapping_sub(crate::port_descriptors::title_image().0)),
                ours = super::camera::ours(),
                frames_the_heads = HEAD_MATCHES[0].swap(0, Relaxed),
                frames_not = HEAD_MATCHES[1].swap(0, Relaxed),
                nearest_not = f32::from_bits(HEAD_MISS.load(Relaxed)),
                made,
                none,
                scene,
                "the headset mode: one camera: how solid the character is, the title's writes of it and where the last came from"
            );
        }
        if VIEW_NOTED.compare_exchange(1, 2, Relaxed, Relaxed).is_ok() {
            let v: [f32; 12] = std::array::from_fn(|k| f32::from_bits(VIEW_NUMBERS[k].load(Relaxed)));
            tracing::info!(view = format_args!("{:#x}", MAIN.load(Relaxed)), followed = format_args!("{:#x}", followed()), numbers = ?v, "the headset mode: the main view's own numbers, 0x6d0 bytes in");
        }
    }
}

/// A place of the title's (in the grid cell `its`) as it stands in the grid
/// cell `cell`.
pub(super) fn in_cell(place: [f32; 3], its: u32, cell: u32) -> [f32; 3] {
    into_cell(place, its, cell)
}

/// A place of the title's as it stands in the grid cell `cell`.
fn into_cell(place: [f32; 3], its: u32, cell: u32) -> [f32; 3] {
    let cells = |c: u32| [f32::from(c as u16 as i16), f32::from((c >> 16) as u16 as i16)];
    let (a, b) = (cells(its), cells(cell));
    [place[0] + (a[0] - b[0]) * CELL, place[1] + (a[1] - b[1]) * CELL, place[2]]
}

/// The character the title's camera follows now (0: it follows something
/// else, a vehicle the character is in, or nothing).
pub(super) fn followed_character() -> usize {
    let it = followed();
    if it != 0 && super::hunt::pointer(it) == Some(crate::port_descriptors::title_image().0 + CHARACTER) { it } else { 0 }
}

/// Whether the title's camera follows a vehicle the character is in (it
/// follows something that is not a character, and first person is on).
pub(crate) fn in_vehicle() -> bool {
    super::camera::on() && followed() != 0 && followed_character() == 0
}

/// Whether the character is in a vehicle the title's camera follows, first
/// person or not (for the keyboard: W and S are the pedals there). What the
/// camera follows is then a thing of the title's that is not a character:
/// its first eight bytes point into the title's image, its own matrix's
/// rows are of length one, and the title's camera stands near it. Asked of
/// the title's memory ten times a second at most.
pub(crate) fn driving() -> bool {
    static KEPT: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((when, was)) = *kept
        && when.elapsed().as_millis() < 100
    {
        return was;
    }
    let now = (|| {
        let (base, size) = crate::port_descriptors::title_image();
        let it = followed();
        if base == 0 || it == 0 {
            return None;
        }
        let kind = super::hunt::pointer(it)?;
        if kind == base + CHARACTER || !(base..base + size).contains(&kind) {
            return None;
        }
        let m = super::hunt::floats16(it + 0x40)?;
        let length = |r: usize| (m[r * 4].powi(2) + m[r * 4 + 1].powi(2) + m[r * 4 + 2].powi(2)).sqrt();
        if !(0..3).all(|r| (length(r) - 1.0).abs() < 0.05) {
            return None;
        }
        let (camera, cell) = super::hunt::placed(UPSTREAM)?;
        let at = into_cell([m[12], m[13], m[14]], m[15].to_bits(), cell);
        (0..3).all(|k| (camera[k] - at[k]).abs() < 60.0).then_some(())
    })()
    .is_some();
    *kept = Some((std::time::Instant::now(), now));
    now
}

/// Whether the title's camera was put on the character's head lately (in
/// the last ninety frames' count, or since).
pub(crate) fn on_head() -> bool {
    MADE.load(Relaxed) > 0 || ON_HEAD.load(Relaxed)
}

/// What the title's camera follows, where the title's memory is (0: none).
pub(super) fn followed() -> usize {
    super::hunt::pointer(FOLLOWED).filter(|p| (0x1_0000_0000..0x7000_0000_0000).contains(p)).unwrap_or(0)
}

/// The character's body, in the grid cell `cell`: its hips and the way it
/// faces (level). There when the title's camera follows a character on foot:
/// what it follows is a character (by the kind of thing it is: the first
/// eight bytes of every thing of the title's say that), it stands upright,
/// and it is near where the title's camera stands, `near`.
fn body_and_head(cell: u32, near: [f32; 3]) -> Option<([f32; 3], [f32; 2], Option<[f32; 3]>)> {
    // The character: the one the title's camera follows, or the one last
    // followed while the camera follows the vehicle it sits in.
    let on_foot = followed_character();
    let it = if on_foot != 0 { on_foot } else { super::arms::character() };
    if it == 0 || super::hunt::pointer(it)? != crate::port_descriptors::title_image().0 + CHARACTER {
        return None;
    }
    let m = super::hunt::floats16(it + 0x40)?;
    let hips = into_cell([m[12], m[13], m[14]], m[15].to_bits(), cell);
    let rows = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
    // On foot it stands upright; in a vehicle it may lean with it.
    // (Not asked to stand upright: it swims, climbs, falls; and where it
    // was, a view that went to and fro between the head's and the title's
    // own with every wave.)
    let upright = m[10] > 0.5 || on_foot != 0;
    let faces = m[4].hypot(m[5]);
    let ok = upright && faces > 0.3 && hips.iter().chain(&near).all(|v| v.is_finite()) && (0..3).all(|k| (hips[k] - near[k]).abs() < 15.0);
    if !ok {
        return None;
    }
    let faces = [m[4] / faces, m[5] / faces];
    // The head: the head bone where the title's pose has it (the eyes then
    // go with the body as it bends, sits, leans), made steady; else the
    // title's camera's own point for it, else over the hips.
    let bone = super::arms::head_bone().map(|at| std::array::from_fn::<f32, 3, _>(|c| (0..3).map(|r| at[r] * rows[r][c]).sum()));
    let soft = super::hunt::placed(HEAD).map(|(soft, soft_cell)| into_cell(soft, soft_cell, cell)).map(|soft| std::array::from_fn::<f32, 3, _>(|k| soft[k] - hips[k]));
    if let Some(over) = soft {
        for k in 0..3 {
            HEAD_SEEN[k].store(over[k].to_bits(), Relaxed);
        }
    }
    let stands = [0.13 * faces[0], 0.13 * faces[1], 0.72];
    // The head bone sits where the neck meets the head: the head's middle a
    // little up and ahead of it.
    let wanted = bone.map(|b| [b[0] + 0.03 * faces[0], b[1] + 0.03 * faces[1], b[2] + 0.07]).or(soft.filter(|s| on_foot != 0 && (0..3).map(|k| (s[k] - stands[k]).powi(2)).sum::<f32>() < 0.8 * 0.8));
    let over = steady(wanted, stands);
    Some((hips, faces, Some(std::array::from_fn(|k| hips[k] + over[k]))))
}

/// The head from the hips, made steady. The title's point for the head is
/// not the same from one reading to the next (it goes to and fro by some
/// centimetres, and now and then holds another place for a frame): eyes put
/// on it as it comes shake the whole picture. So the eyes go after it
/// slowly (a fifth of a second), a reading far from where they are counts
/// only once it has stood for a quarter of a second, and with no reading
/// they go to where a standing character's head is (`stands`).
/// A yaw kept follows the one wanted through a slack (radians): it does not
/// move while the wanted one stays within the slack of it, and beyond that
/// follows at that distance. What only shakes within the slack is not there
/// at all; a turn comes through whole.
fn slacked(kept: f32, wanted: f32, slack: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let d = (wanted - kept + PI).rem_euclid(TAU) - PI;
    if d > slack {
        kept + d - slack
    } else if d < -slack {
        kept + d + slack
    } else {
        kept
    }
}

/// The way the body faces (level, in the world), from the one wanted this
/// frame: through a slack of `VICTORY_VR_YAW_SLACK` degrees (0.7).
fn body_looks(wanted: [f32; 2]) -> [f32; 2] {
    static KEPT: Mutex<Option<f32>> = Mutex::new(None);
    static SLACK: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    let slack = *SLACK.get_or_init(|| super::number("VICTORY_VR_YAW_SLACK", 0.7).clamp(0.0, 10.0).to_radians());
    let w = wanted[1].atan2(wanted[0]);
    if !w.is_finite() {
        return wanted;
    }
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let yaw = kept.map_or(w, |k| slacked(k, w, slack));
    *kept = Some(yaw);
    [yaw.cos(), yaw.sin()]
}

/// How the title's cameras stand to each other, for the log (every 60th
/// main view): the camera handed in where the view's is set, the frames
/// upstream of it, and how much the camera handed in turns from frame to
/// frame by itself.
static CAMERAS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn cameras_noted(theirs: [[f32; 3]; 3], place: [f32; 3], cell: u32) {
    struct Kept {
        n: u32,
        yaw: Option<f32>,
        last: f32,
        sum: f32,
        most: f32,
        back: u32,
    }
    static KEPT: Mutex<Kept> = Mutex::new(Kept { n: 0, yaw: None, last: 0.0, sum: 0.0, most: 0.0, back: 0 });
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let yaw = (-theirs[2][1]).atan2(-theirs[2][0]);
    if let Some(was) = k.yaw {
        let d = slacked(was, yaw, 0.0) - was;
        k.sum += d.abs();
        k.most = k.most.max(d.abs());
        if d * k.last < 0.0 && d.abs() > 1e-4 && k.last.abs() > 1e-4 {
            k.back += 1;
        }
        k.last = d;
    }
    k.yaw = Some(yaw);
    k.n += 1;
    if !k.n.is_multiple_of(60) {
        return;
    }
    let r2 = |v: f32| (v * 100.0).round() / 100.0;
    let frame = |at: usize| -> String {
        let (Some((p, c)), Some(m)) = (super::hunt::placed(at), super::hunt::floats16(at - 0x30)) else {
            return "none".into();
        };
        let p = into_cell(p, c, cell);
        let apart = (0..3).map(|i| (p[i] - place[i]).powi(2)).sum::<f32>().sqrt();
        // Its rows are right, ahead, up; the camera handed in looks along minus its back.
        let same_way = -(0..3).map(|i| m[4 + i] * theirs[2][i]).sum::<f32>();
        format!("{} m off, looks the same way by {}", r2(apart), r2(same_way))
    };
    let on_foot = followed_character();
    let it = if on_foot != 0 { on_foot } else { super::arms::character() };
    let seen = if it != 0 { (super::hunt::pointer(it + 0x90), super::hunt::pointer(it + 0x98)) } else { (None, None) };
    let line = format!(
        "{}: the frame at 3d0 {}; the frame at 480 {}; the camera handed in turned {} deg a frame by itself (most {}, back and forth {} of 60); the character's +0x90 {:x?} +0x98 {:x?}",
        if on_foot != 0 { "on foot" } else { "no character followed" },
        frame(UPSTREAM),
        frame(UPSTREAM + 0xb0),
        r2(k.sum.to_degrees() / 60.0),
        r2(k.most.to_degrees()),
        k.back,
        seen.0,
        seen.1
    );
    (k.sum, k.most, k.back) = (0.0, 0.0, 0);
    let mut notes = CAMERAS.lock().unwrap_or_else(|e| e.into_inner());
    if notes.len() < 16 {
        notes.push(line);
    }
}

fn steady(seen: Option<[f32; 3]>, stands: [f32; 3]) -> [f32; 3] {
    struct Kept {
        over: [f32; 3],
        when: std::time::Instant,
        far_since: Option<std::time::Instant>,
    }
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let now = std::time::Instant::now();
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let wanted = seen.unwrap_or(stands);
    let Some(k) = kept.as_mut().filter(|k| now.duration_since(k.when).as_secs_f32() < 1.0) else {
        *kept = Some(Kept { over: wanted, when: now, far_since: None });
        return wanted;
    };
    let dt = now.duration_since(k.when).as_secs_f32();
    k.when = now;
    let far = (0..3).map(|i| (wanted[i] - k.over[i]).powi(2)).sum::<f32>() > 0.12 * 0.12;
    let since = if far { *k.far_since.get_or_insert(now) } else { now };
    if !far {
        k.far_since = None;
    }
    if !far || now.duration_since(since).as_secs_f32() > 0.25 {
        // Slowly while it only sways (a step's bob is the body's, not the
        // eyes'); fast after the posture has changed.
        static SLOW: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
        let slow = *SLOW.get_or_init(|| super::number("VICTORY_VR_EYES_STEADY", 0.8).clamp(0.02, 5.0));
        let by = 1.0 - (-dt / if far { 0.25 } else { slow }).exp();
        for i in 0..3 {
            k.over[i] += (wanted[i] - k.over[i]) * by;
        }
    }
    k.over
}

/// The camera at the character's eyes: its rows (right, up, back) and its
/// place, from the title's own camera's rows and place (in the grid cell
/// `cell`); and the head it was made for. None when no character on foot is
/// followed.
///
/// With no headset the head turns as the title's camera does, on the neck
/// (looking down brings the eyes forward over the chest, not down into
/// it). A headset's head stands where its wearer's is from the centred
/// view, and that view is the character's eyes with its head held straight.
fn make(theirs: [[f32; 3]; 3], place: [f32; 3], cell: u32) -> Option<([[f32; 3]; 3], [f32; 3], M34)> {
    let (hips, faces, head_middle) = body_and_head(cell, place)?;
    let back = theirs[2];
    let l = back[0].hypot(back[1]);
    let [ahead, up] = eyes();
    // The neck: under the head's middle and a little behind it where the
    // head is known (it sways with the body), over the hips otherwise.
    let neck = match head_middle {
        Some(middle) => [middle[0] - 0.07 * faces[0], middle[1] - 0.07 * faces[1], middle[2] - 0.11],
        None => [hips[0] + NECK[0] * faces[0], hips[1] + NECK[0] * faces[1], hips[2] + NECK[1]],
    };
    // The room's axes in the world: a level frame that looks where the
    // title's camera looks (straight up or down: by its up).
    let theirs_look = if l > 1e-3 { [-back[0] / l, -back[1] / l] } else { [theirs[1][0], theirs[1][1]] };
    // The way the body faces: on foot where the title's camera looks, in a
    // vehicle as the character sits in it (the title's camera goes round
    // the vehicle by itself there); either through a slack, so that what
    // only shakes does not turn the world round the head.
    let looks = body_looks(if followed_character() == 0 { faces } else { theirs_look });
    let frame = [[looks[1], -looks[0], 0.0], [0.0, 0.0, 1.0], [-looks[0], -looks[1], 0.0]];
    let head = super::camera::head_free();
    let rows = match head {
        // No headset: the title's own turn.
        None => theirs,
        Some(head) => {
            let axis = |j: usize| -> [f32; 3] { std::array::from_fn(|c| (0..3).map(|k| head[k][j] * frame[k][c]).sum()) };
            [axis(0), axis(1), axis(2)]
        }
    };
    let moved: [f32; 3] = head.map_or([0.0; 3], |head| std::array::from_fn(|c| (0..3).map(|k| head[k][3] * frame[k][c]).sum()));
    let room = frame;
    let at = if moved.iter().all(|v| v.abs() < 1e-6) {
        // A head that only turns: on the neck.
        std::array::from_fn(|c| neck[c] + up * rows[1][c] - ahead * rows[2][c])
    } else {
        // The character's body does not go after the headset: eyes that
        // leave its head look at that head from outside. So they stay in
        // it: no further than three fingers to any side or up, and down as
        // far as the chest, forward of it as they go down.
        let aside = moved[0].hypot(moved[1]);
        let kept = if aside > REACH[0] { REACH[0] / aside } else { 1.0 };
        let high = moved[2].clamp(-REACH[2], REACH[1]);
        let lean = 0.4 * (-high).max(0.0);
        std::array::from_fn(|c| neck[c] + [ahead * looks[0] + lean * faces[0], ahead * looks[1] + lean * faces[1], up][c] + [moved[0] * kept, moved[1] * kept, high][c])
    };
    if let Some(head) = head {
        *EYES_PUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Eyes { at, cell, room, head });
    }
    Some((rows, at, head.unwrap_or(super::math::IDENTITY)))
}

/// Where the eyes were last put, for the arms: their place (from the grid
/// cell's corner) and the cell, the room's axes in the world (rows: right,
/// up, back), and the head (from the centred view) they were put for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Eyes {
    pub at: [f32; 3],
    pub cell: u32,
    pub room: [[f32; 3]; 3],
    pub head: M34,
}

static EYES_PUT: Mutex<Option<Eyes>> = Mutex::new(None);

pub(super) fn eyes_put() -> Option<Eyes> {
    *EYES_PUT.lock().unwrap_or_else(|e| e.into_inner())
}

fn made_for(back: [f32; 3], head: M34) {
    MADE.fetch_add(1, Relaxed);
    let mut heads = HEADS.lock().unwrap_or_else(|e| e.into_inner());
    if heads.len() >= 12 {
        heads.remove(0);
    }
    heads.push((back, head));
}

/// The title is about to set a view's camera: `rcx` the view, `rdx` the
/// matrix.
fn on_set_camera(_k: usize, _at: usize, r: &mut super::trap::CONTEXT) {
    let (view, m) = (r.Rcx as usize, r.Rdx as *mut f32);
    if m.is_null() || !super::camera::on() {
        return;
    }
    // The main view's: by where the call returns to (the stopped thread's
    // stack has it on top).
    // SAFETY: the stack of a thread about to run a function's first
    // instruction.
    let from = unsafe { (r.Rsp as *const u64).read_volatile() } as usize;
    if from != crate::port_descriptors::title_image().0 + MAIN_CALL {
        return;
    }
    if MAIN.swap(view, Relaxed) != view && VIEW_NOTED.load(Relaxed) == 0 {
        for (k, slot) in VIEW_NUMBERS.iter().enumerate() {
            // SAFETY: the title's view object, a few thousand bytes long.
            slot.store(unsafe { ((view + 0x6d0 + k * 4) as *const u32).read_unaligned() }, Relaxed);
        }
        VIEW_NOTED.store(1, Relaxed);
    }
    // SAFETY: the matrix the title hands its own function: sixteen floats.
    let row = |i: usize| -> [f32; 3] { unsafe { [m.add(i * 4).read_unaligned(), m.add(i * 4 + 1).read_unaligned(), m.add(i * 4 + 2).read_unaligned()] } };
    let (theirs, place) = ([row(0), row(1), row(2)], row(3));
    // The camera as the title hands it in, for the hunt up from here.
    for k in 0..3 {
        INPUT[k].store(place[k].to_bits(), Relaxed);
        INPUT[3 + k].store(theirs[2][k].to_bits(), Relaxed);
        INPUT[6 + k].store(theirs[0][k].to_bits(), Relaxed);
        INPUT[9 + k].store(theirs[1][k].to_bits(), Relaxed);
    }
    // SAFETY: the matrix's last word: the place's grid cell.
    cameras_noted(theirs, place, unsafe { m.add(15).cast::<u32>().read_unaligned() });
    // A scene of the title's own (a cut scene, a scripted shot): the camera
    // handed in is not the one that follows the character, whose place we
    // put on the eyes upstream. It is left as it is (the headset shows that
    // frame as a relief, standing where the title's camera stands).
    // (The camera that follows the character hands its frame on at
    // [`UPSTREAM`]: its own place there, or the eyes we put there.)
    if followed_character() != 0
        && let Some((there, its)) = super::hunt::placed(UPSTREAM)
    {
        // SAFETY: as above.
        let cell = unsafe { m.add(15).cast::<u32>().read_unaligned() };
        let put = into_cell(there, its, cell);
        let apart = (0..3).map(|k| (put[k] - place[k]).powi(2)).sum::<f32>().sqrt();
        if apart.is_nan() || apart >= 0.6 {
            SCENE.fetch_add(1, Relaxed);
            return;
        }
    }
    if (0..TAKEN).any(|k| FRAME_AT[k].load(Relaxed) != 0 && !FRAME_PLACE[k].load(Relaxed)) {
        // A whole frame is made the head's upstream already: this comes
        // from it.
        return;
    }
    // SAFETY: as above.
    let cell = unsafe { m.add(15).cast::<u32>().read_unaligned() };
    let Some((rows, at, head)) = make(theirs, place, cell) else {
        NO_HEAD.fetch_add(1, Relaxed);
        return;
    };
    // SAFETY: as above; the rows' fourth floats and the cell are left.
    unsafe {
        for (i, row) in rows.iter().chain([&at]).enumerate() {
            for (c, v) in row.iter().enumerate() {
                m.add(i * 4 + c).write_unaligned(*v);
            }
        }
    }
    made_for(rows[2], head);
}

/// Cameras of the title's own upstream of the view (the game's: what the
/// hair, the water and what is in view at all are laid out by), taken over:
/// one at a time. Each is the address of a place (three floats and the cell),
/// 0 none; and either a whole frame (the rows right, ahead and up stand 48,
/// 32 and 16 bytes before the place: all of it is made the head's, and the
/// view's camera is then left as it comes) or a place alone (only where the
/// camera stands is put there; its turn is still made where the view's
/// camera is set).
const TAKEN: usize = 1;
static FRAME_AT: [AtomicUsize; TAKEN] = [const { AtomicUsize::new(0) }; TAKEN];
static FRAME_PLACE: [AtomicBool; TAKEN] = [const { AtomicBool::new(false) }; TAKEN];
/// What we last put there (rows and place), and the title's own as last
/// seen there (the title may not write all of it again: then ours of the
/// frame before still stands there, and is not the title's).
type Frame = ([[f32; 3]; 3], [f32; 3]);
static FRAME_OURS: [Mutex<(Option<Frame>, Option<Frame>)>; TAKEN] = [const { Mutex::new((None, None)) }; TAKEN];

/// The title's cameras at `places` are taken over (each: the address of the
/// place, and whether the place alone); none: none is.
pub(super) fn take_frames(places: &[(usize, bool)]) {
    for k in 0..TAKEN {
        let (at, alone) = places.get(k).copied().unwrap_or((0, false));
        FRAME_AT[k].store(at, Relaxed);
        FRAME_PLACE[k].store(alone, Relaxed);
        *FRAME_OURS[k].lock().unwrap_or_else(|e| e.into_inner()) = (None, None);
        super::trap::set(k, if at == 0 { 0 } else { at + 8 }, Some(on_frame));
    }
    let armed = super::trap::arm();
    tracing::info!(places = format_args!("{places:x?}"), armed, "the headset mode: cameras of the title's upstream of the view are taken over");
}

/// The title has just written the height of the place of a camera taken
/// over.
fn on_frame(k: usize, height: usize, _r: &mut super::trap::CONTEXT) {
    let at = height - 8;
    if k >= TAKEN || !super::camera::on() || FRAME_AT[k].load(Relaxed) != at {
        return;
    }
    if FRAME_PLACE[k].load(Relaxed) {
        // The place alone: the eyes, by the turn the title's camera last
        // had where the view's camera is set.
        let p = at as *mut f32;
        // SAFETY: the place: three floats and the cell.
        let (there, cell) = unsafe { ([p.read_unaligned(), p.add(1).read_unaligned(), p.add(2).read_unaligned()], p.add(3).cast::<u32>().read_unaligned()) };
        let Some(theirs) = rows_in() else {
            return;
        };
        let Some((made_rows, mut eyes, _)) = make(theirs, there, cell) else {
            NO_HEAD.fetch_add(1, Relaxed);
            return;
        };
        // Ahead of where the camera made looks, level.
        let (by, back) = (f32::from_bits(UPSTREAM_AHEAD.load(Relaxed)), made_rows[2]);
        let l = back[0].hypot(back[1]);
        if by != 0.0 && l > 1e-3 {
            eyes[0] -= by * back[0] / l;
            eyes[1] -= by * back[1] / l;
        }
        // SAFETY: as above.
        unsafe {
            for (c, v) in eyes.iter().enumerate() {
                p.add(c).write_unaligned(*v);
            }
        }
        return;
    }
    let m = at as *mut f32;
    // SAFETY: the frame's rows and place: floats before and at `at`.
    let row = |from: isize| -> [f32; 3] { unsafe { [m.offset(from).read_unaligned(), m.offset(from + 1).read_unaligned(), m.offset(from + 2).read_unaligned()] } };
    let there: Frame = ([row(-12), row(-8), row(-4)], row(0));
    // SAFETY: as above.
    let cell = unsafe { m.add(3).cast::<u32>().read_unaligned() };
    let theirs = {
        let mut ours = FRAME_OURS[k].lock().unwrap_or_else(|e| e.into_inner());
        let mut theirs = ours.1.unwrap_or(there);
        match ours.0 {
            // What is not ours of the last time is the title's, written since.
            Some(put) => {
                if there.0 != put.0 {
                    theirs.0 = there.0;
                }
                if there.1 != put.1 {
                    theirs.1 = there.1;
                }
            }
            None => theirs = there,
        }
        ours.1 = Some(theirs);
        theirs
    };
    // Its rows are right, ahead, up.
    let ([right, ahead, up], place) = theirs;
    // One camera's frame is a copy of the frame before it while the title's
    // camera is the one that goes round the character (or its vehicle). In
    // a scene of the title's own it is not: it is left as it is then.
    if at == HANDED_ON
        && one_camera()
        && let Some((first, its)) = super::hunt::placed(UPSTREAM)
    {
        let first = into_cell(first, its, cell);
        let apart = (0..3).map(|i| (first[i] - place[i]).powi(2)).sum::<f32>().sqrt();
        if apart.is_nan() || apart >= 0.6 {
            SCENE.fetch_add(1, Relaxed);
            FRAME_OURS[k].lock().unwrap_or_else(|e| e.into_inner()).0 = None;
            return;
        }
    }
    let Some((rows, eyes, head)) = make([right, up, ahead.map(|v| -v)], place, cell) else {
        NO_HEAD.fetch_add(1, Relaxed);
        return;
    };
    let ours: Frame = ([rows[0], rows[2].map(|v| -v), rows[1]], eyes);
    // SAFETY: as above.
    unsafe {
        for (i, row) in ours.0.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                m.offset(-12 + (i * 4 + c) as isize).write_unaligned(*v);
            }
        }
        for (c, v) in ours.1.iter().enumerate() {
            m.add(c).write_unaligned(*v);
        }
    }
    FRAME_OURS[k].lock().unwrap_or_else(|e| e.into_inner()).0 = Some(ours);
    made_for(rows[2], head);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_frame_is_fitted_to_the_headset_s_view() {
        // A headset of about 108 degrees across both eyes and 100 high.
        let eyes = [[-1.39, 1.15, -1.19, 1.19], [-1.15, 1.39, -1.19, 1.19]];
        let (degrees, shape) = super::fit(eyes, 8f32.to_radians(), 3f32.to_radians()).unwrap();
        assert!((degrees - 2.0 * (1.19f32.atan().to_degrees() + 3.0)).abs() < 0.01, "{degrees}");
        let across = 2.0 * (shape * (degrees / 2.0).to_radians().tan()).atan().to_degrees();
        assert!((across - 2.0 * (1.39f32.atan().to_degrees() + 8.0)).abs() < 0.05, "{across}");
        // Narrower than 16:9 at 110 high (137 across).
        assert!(across < 125.0 && shape < 1.5, "{across} {shape}");
        // Nonsense: none.
        assert!(super::fit([[0.0; 4]; 2], 0.1, 0.1).is_none());
    }

    #[test]
    fn a_frame_is_the_head_s_whose_way_is_nearest() {
        let head = |x: f32| {
            let mut m = super::super::math::IDENTITY;
            m[0][3] = x;
            m
        };
        let heads = vec![([0.0, 0.0, 1.0], head(1.0)), ([0.0, 0.0995, 0.995], head(2.0)), ([0.0, 0.0, 1.0], head(3.0))];
        // The latest of two equals, and a way a little off still found.
        let (dot, h) = super::nearest_head(&heads, [0.0, 0.002, 0.999_998]).unwrap();
        assert!(dot > super::HEAD_MATCH && h[0][3] == 3.0, "{dot} {}", h[0][3]);
        let (_, h) = super::nearest_head(&heads, [0.0, 0.1, 0.995]).unwrap();
        assert_eq!(h[0][3], 2.0);
        // Ten degrees off: nearest, but not near enough.
        let (dot, _) = super::nearest_head(&heads, [0.0, -0.1736, 0.9848]).unwrap();
        assert!(dot < super::HEAD_MATCH);
        assert!(super::nearest_head(&[], [0.0, 0.0, 1.0]).is_none());
    }

    #[test]
    fn a_slack_holds_what_shakes_and_lets_a_turn_through() {
        let slack = 0.7f32.to_radians();
        // Half a degree of shake: the yaw kept does not move at all.
        let mut kept = 0.0f32;
        for i in 0..500 {
            kept = super::slacked(kept, 0.5f32.to_radians() * (i as f32 * 1.7).sin(), slack);
        }
        assert_eq!(kept, 0.0);
        // A turn of 200 degrees, ten a frame, through the half turn: followed, the slack behind.
        for i in 1..=20 {
            kept = super::slacked(kept, (i as f32 * 10.0).to_radians(), slack);
        }
        let end = 200f32.to_radians();
        assert!((kept - (end - slack)).abs() < 1e-3, "{kept}");
        // And the short way over the half turn.
        let kept = super::slacked(170f32.to_radians(), (-170f32).to_radians(), slack);
        assert!((kept - (190f32.to_radians() - slack)).abs() < 1e-3, "{kept}");
    }
}
