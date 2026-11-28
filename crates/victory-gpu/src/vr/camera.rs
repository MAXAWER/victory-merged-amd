//! (Local) The title's camera among its constants.
//!
//! The headset mode shows the frame the title's own camera drew. For a view
//! from the character's eyes the camera itself has to stand there: its
//! matrices, which the title writes into constant buffers its draws name,
//! have to be found and moved.
//!
//! **The probe** (`VICTORY_VR_CAMERA_PROBE=<folder>`): every constant buffer
//! a draw names is counted for the frame (its address in title memory, its
//! size, how many times); when a file `go` appears in the folder, the next
//! frame's buffers are written there as `cam_<n>.txt` (a line `B <address>
//! <size> <times named> <kind>` and a line of their bytes in hex for each;
//! kind 0 a table's constant buffer, 1 a root one, 2 a root buffer a shader
//! reads: bones come that way), and `go` is removed. A script outside looks for the
//! matrices in them. Counting costs the submitting thread a lock for every
//! buffer named: for looking, not for playing.

use std::collections::HashMap;
use std::io::Write;

use super::math::M34;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// A buffer the frame's draws named: its size (0 not known: a root one), how
/// many times, and as what (0 a table's constant buffer, 1 a root constant
/// buffer, 2 a root buffer read by a shader).
type Seen = HashMap<u64, (u32, u32, u8)>;

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
static WRITTEN: AtomicU32 = AtomicU32::new(0);

/// How many of a frame's buffers are written, and how much of each.
const MOST: usize = 2500;
const BYTES: usize = 16 << 10;
/// How much of a root buffer a shader reads is written, and of a buffer a
/// table's view shows.
const READ_BYTES: usize = 4 << 10;
const VIEW_BYTES: usize = 256 << 10;

fn folder() -> Option<&'static std::path::Path> {
    static FOLDER: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    FOLDER.get_or_init(|| std::env::var_os("VICTORY_VR_CAMERA_PROBE").filter(|v| !v.is_empty()).map(Into::into)).as_deref()
}

/// A draw names the constant buffer at `address` of title memory.
pub(crate) fn seen(address: u64, size: u32, kind: u8) {
    if folder().is_none() || address == 0 {
        return;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let entry = seen.get_or_insert_with(HashMap::new).entry(address).or_insert((size, 0, kind));
    entry.0 = entry.0.max(size);
    entry.1 += 1;
}

/// How many bytes from `address` on can be read, `most` at most.
fn readable(address: u64, most: usize) -> usize {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery};
    // SAFETY: plain data for the query to fill.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a query of our own address space into a struct of ours.
    let got = unsafe { VirtualQuery(address as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    if got == 0 || info.State != MEM_COMMIT || info.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0 {
        return 0;
    }
    let end = info.BaseAddress as u64 + info.RegionSize as u64;
    most.min(end.saturating_sub(address) as usize)
}

/// The title's frame is over: the buffers counted for it are forgotten, or,
/// when asked for, written out first.
pub(crate) fn frame_done() {
    super::hunt::frame();
    {
        // This frame is the frame before now.
        let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
        *drawn = (None, drawn.0);
    }
    fp_keys();
    super::own::keep();
    super::arms::keep(folder());
    // Where the title's camera numbers were is kept for the next run: in
    // the probe's folder, or with the system's temporary files.
    static NOTES: OnceLock<std::path::PathBuf> = OnceLock::new();
    super::hunt::hold_fov(own_fov(), folder().unwrap_or_else(|| NOTES.get_or_init(std::env::temp_dir)));
    let Some(folder) = folder() else {
        return;
    };
    let Some(seen) = SEEN.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    if folder.join("hunt").exists() && std::fs::remove_file(folder.join("hunt")).is_ok() {
        super::hunt::start(folder);
    }
    if folder.join("hunt_place").exists() && std::fs::remove_file(folder.join("hunt_place")).is_ok() {
        super::hunt::start_place(folder);
    }
    if let Ok(said) = std::fs::read_to_string(folder.join("spy")) {
        let _ = std::fs::remove_file(folder.join("spy"));
        let view = super::own::main_view();
        let places = said.split_whitespace().filter_map(|v| match v.strip_prefix("view+") {
            Some(from) => usize::from_str_radix(from, 16).ok().filter(|_| view != 0).map(|o| view + o),
            None => usize::from_str_radix(v.trim_start_matches("0x"), 16).ok(),
        });
        super::hunt::start_spy(folder, places.collect());
    }
    if let Ok(said) = std::fs::read_to_string(folder.join("hold")) {
        let _ = std::fs::remove_file(folder.join("hold"));
        let said = said.trim();
        let (offset, bits) = said.split_once(':').unwrap_or(("0", "0"));
        super::own::hold_bits(usize::from_str_radix(offset, 16).unwrap_or(0), u8::from_str_radix(bits.trim_start_matches('-'), 16).unwrap_or(0), bits.starts_with('-'));
    }
    if let Ok(said) = std::fs::read_to_string(folder.join("lens")) {
        let _ = std::fs::remove_file(folder.join("lens"));
        let v: Vec<f32> = said.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        super::own::lens(v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0));
    }
    if let Ok(said) = std::fs::read_to_string(folder.join("lens_at")) {
        let _ = std::fs::remove_file(folder.join("lens_at"));
        super::own::lens_place(usize::from_str_radix(said.trim().trim_start_matches("0x"), 16).unwrap_or(0));
    }
    if let Ok(said) = std::fs::read_to_string(folder.join("ahead")) {
        let _ = std::fs::remove_file(folder.join("ahead"));
        super::own::upstream_ahead(said.trim().parse().unwrap_or(0.0));
    }
    if let Ok(said) = std::fs::read_to_string(folder.join("hunt_view")) {
        let _ = std::fs::remove_file(folder.join("hunt_view"));
        // Offsets from the view object's start, hexadecimal: the heights
        // to trap (not said: the camera's place in its two matrices).
        let offsets: Vec<usize> = said.split_whitespace().filter_map(|v| usize::from_str_radix(v.trim_start_matches("0x"), 16).ok()).collect();
        super::hunt::start_view(folder, if offsets.is_empty() { vec![0x118, 0x218] } else { offsets });
    }
    if let Ok(said) = std::fs::read_to_string(folder.join("try_frame")) {
        let _ = std::fs::remove_file(folder.join("try_frame"));
        // Addresses in hex; one ending in `p` is a place alone.
        let places: Vec<(usize, bool)> = said
            .split_whitespace()
            .filter_map(|v| {
                let alone = v.ends_with('p');
                usize::from_str_radix(v.trim_end_matches('p').trim_start_matches("0x"), 16).ok().filter(|at| *at != 0).map(|at| (at, alone))
            })
            .collect();
        super::own::by_hand(&places);
    }
    if folder.join("hunt_frames").exists() && std::fs::remove_file(folder.join("hunt_frames")).is_ok() {
        super::hunt::start_frames(folder);
    }
    if folder.join("chase").exists() && std::fs::remove_file(folder.join("chase")).is_ok() {
        super::hunt::start_chase(folder);
    }
    if let Ok(said) = std::fs::read_to_string(folder.join("dump_code")) {
        let _ = std::fs::remove_file(folder.join("dump_code"));
        super::hunt::dump(folder, &said);
    }
    // A file `fov` with degrees in it, and the nearest depth after a comma:
    // the title's own frame that high, by the title's own numbers (0: as
    // the title had it).
    if let Ok(said) = std::fs::read_to_string(folder.join("fov")) {
        let _ = std::fs::remove_file(folder.join("fov"));
        let v: Vec<f32> = said.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        let degrees = v.first().copied().unwrap_or(0.0);
        *OWN_FOV.lock().unwrap_or_else(|e| e.into_inner()) = (degrees > 0.0).then(|| (degrees.clamp(30.0, 140.0).to_radians(), v.get(1).copied().unwrap_or(0.0)));
        tracing::info!(degrees, "the headset mode: the title's own frame is asked to be that high");
    }

    let go = folder.join("go");
    if !go.exists() {
        return;
    }
    let _ = std::fs::remove_file(&go);
    let n = WRITTEN.fetch_add(1, Relaxed);
    // Constant buffers large enough for a palette of bones, the buffers of
    // tables' views, and the views' own blocks; root buffers are packed
    // meshes, and are left out.
    let mut most: Vec<(u64, (u32, u32, u8))> = seen.into_iter().filter(|(_, (size, _, kind))| *kind == 3 || (*kind == 0 && *size >= 288)).collect();
    most.sort_by_key(|(address, (size, times, kind))| (*kind != 3, *size == 480, std::cmp::Reverse(*times), *address));
    most.truncate(MOST);
    let mut text = Vec::new();
    for (address, (size, times, kind)) in &most {
        let want = match (*kind, *size) {
            (3, size) => (size as usize).min(VIEW_BYTES),
            (2, _) => READ_BYTES,
            (_, 0) => 2048,
            (_, size) => (size as usize).min(BYTES),
        };
        let len = readable(*address, want);
        // SAFETY: committed, readable memory of that length (asked just
        // now; the title's rings stay mapped).
        let bytes = unsafe { std::slice::from_raw_parts(*address as *const u8, len) };
        let _ = writeln!(text, "B {address:x} {size} {times} {kind}");
        for b in bytes {
            let _ = write!(text, "{b:02x}");
        }
        let _ = writeln!(text);
    }
    let path = folder.join(format!("cam_{n:03}.txt"));
    match std::fs::write(&path, text) {
        Ok(()) => tracing::info!(buffers = most.len(), path = %path.display(), "the camera probe: a frame's most named constant buffers are written"),
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "the camera probe: could not write"),
    }
}

/// What a frame of the title was drawn with in first person: the head (its
/// place and turn from the centred view, in the room's axes: right, up,
/// back), the tangents of half the frame's width and height, the nearest
/// depth, and the view itself (the world's axes into the head's, and the
/// eyes' place from the title's camera in the world's axes).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drawn {
    pub(crate) head: M34,
    pub(crate) tangents: [f32; 2],
    pub(crate) near: f32,
    turn: [[f32; 3]; 3],
    eye: [f32; 3],
}

/// The head as the headset has it now, from the centred view (none: no
/// headset, the title's view only moved to the eyes).
static HEAD: Mutex<Option<M34>> = Mutex::new(None);
/// What this frame of the title is drawn with (said by its first view moved,
/// until its present), and the frame before.
static DRAWN: Mutex<(Option<Drawn>, Option<Drawn>)> = Mutex::new((None, None));
/// How far to the left of straight ahead (the centred view's ahead) the
/// headset's head looks, radians, while first person is on and the title's
/// camera is the head's; nothing otherwise (no headset, or the title's own
/// camera in a scene of its own).
pub(crate) fn head_yaw() -> Option<f32> {
    if !super::own::active() || !super::own::on_head() {
        return None;
    }
    let head = (*HEAD.lock().unwrap_or_else(|e| e.into_inner()))?;
    // Its ahead: minus its back axis, in the room's axes (x right, z back).
    let (x, z) = (-head[0][2], -head[2][2]);
    (x.hypot(z) > 1e-3).then(|| (-x).atan2(-z))
}

/// The controllers, left and right, in the room's axes the head is told in
/// (from the centred view), as last told.
static HANDS: Mutex<[Option<M34>; 2]> = Mutex::new([None, None]);

pub(crate) fn hands_are(hands: [Option<M34>; 2]) {
    *HANDS.lock().unwrap_or_else(|e| e.into_inner()) = hands;
}

pub(super) fn hands() -> [Option<M34>; 2] {
    *HANDS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a headset's head is there.
pub(super) fn headset() -> bool {
    HEAD.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The head to make the title's camera with: the headset's, or one tried
/// with no headset; none: the title's own turn.
pub(super) fn head_free() -> Option<M34> {
    HEAD.lock().unwrap_or_else(|e| e.into_inner()).or(*FP_TRY.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The headset's head for the title's next frame.
pub(crate) fn head_is(head: Option<M34>) {
    *HEAD.lock().unwrap_or_else(|e| e.into_inner()) = head;
}

/// Whether the title's camera is moved to the character's eyes.
pub(crate) fn on() -> bool {
    FP_ON.load(Relaxed) && fp_place().is_some()
}

/// Whether the title's last frame, or the one it is drawing, was drawn with
/// the head's camera (not in a scene of the title's own).
pub(crate) fn ours() -> bool {
    let d = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    d.0.is_some() || d.1.is_some()
}

/// What the frame being presented was drawn with, in first person.
pub(crate) fn drawn() -> Option<Drawn> {
    DRAWN.lock().unwrap_or_else(|e| e.into_inner()).0
}

/// **First person** (`VICTORY_VR_FP=<right>,<up>,<back>`, metres; F11 turns
/// it on and off while playing, off at the start).
///
/// What the probe found: the title draws relative to its camera, and gives
/// every pass one block of 480 bytes for a view (30 rows of four floats,
/// vectors as rows): the view matrix (rows 0-3, its fourth row 0 0 0 1), the
/// projection (4-7: a perspective one looking down -z, the nearest depth at
/// 1, no farthest), the view's inverse (8-11), the camera's place in the
/// world (12) and from its grid cell (13), the frame before's view (14-17,
/// its fourth row what the camera moved since) and projection (18-21), and
/// the two products, view by projection (22-25, 26-29).
///
/// The title's own camera is put on the character's head where the title
/// sets it ([`super::own`]): the view that comes here is the head's already.
/// Here the frame's main view is told from the others (a frame has a
/// mirror's for the water, and more), what it was drawn with is kept for
/// the headset's scene, and the frame before's view in the block is made
/// ours of the frame before (the title makes it from its own camera of the
/// frame before, not from the head's: everything would seem to have moved
/// by the way between the two). So that the title draws all the headset
/// shows, its frame is made wide at the title's own numbers
/// ([`super::hunt::hold_fov`]).
pub(crate) fn first_person(address: u64, size: u32) {
    if size != 480 {
        return;
    }
    let f = address as *mut f32;
    // SAFETY: a constant buffer of 480 bytes of title memory that a draw
    // names: 120 floats, read and written unaligned.
    unsafe {
        let get = |i: usize| f.add(i).read_unaligned();
        let set = |i: usize, v: f32| f.add(i).write_unaligned(v);
        // A view with a perspective projection down -z.
        if get(15) != 1.0 || [get(3), get(7), get(11)] != [0.0; 3] || get(16) <= 0.0 || get(21) <= 0.0 || get(27) != -1.0 || get(31) != 0.0 || get(17) != 0.0 || get(20) != 0.0 {
            return;
        }
        // For choosing the main view: its projection as the title made it
        // (ours leaves it and the camera's place alone), every time a draw
        // names it.
        super::hunt::saw(get(16), get(21), [get(48), get(49), get(50)]);
        // Not moved yet, and the main view's (a frame has others: a mirror's
        // for the water... they stay the title's own): its camera stands
        // where the frame before's main view's did.
        if !FP_ON.load(Relaxed) || [get(12), get(13), get(14)] != [0.0; 3] {
            return;
        }
        let Some(main) = super::hunt::main_place() else {
            return;
        };
        if (0..3).any(|k| (get(48 + k) - main[k]).abs() > 1.5) {
            return;
        }
        let three = |m: usize, r: usize| [get(m + r * 4), get(m + r * 4 + 1), get(m + r * 4 + 2)];
        let view: [[f32; 3]; 3] = std::array::from_fn(|r| three(0, r));
        if super::own::active() {
            // The title's own camera is the head's already, and the view
            // its own. What the frame was drawn with is kept (the head the
            // camera was made for, found by where the view looks; in `eye`
            // the camera's place as the block has it).
            let (now, before) = {
                let mut d = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
                if d.0.is_none()
                    && let Some(head) = super::own::head_for([view[0][2], view[1][2], view[2][2]])
                {
                    d.0 = Some(Drawn { head, tangents: [1.0 / get(16), 1.0 / get(21)], near: get(30), turn: view, eye: [get(48), get(49), get(50)] });
                }
                (d.0, d.1)
            };
            // The frame before's view is made by the title from its own
            // camera, not from ours of the frame before: everything would
            // seem to have moved by the way between the two. Ours is put
            // there: the turn of the frame before, and how far its camera
            // stood from this frame's (the block's places are minus the
            // cameras': this one's less the one before's).
            if let (Some(now), Some(before)) = (now, before)
                && get(56) != before.turn[0][0]
            {
                let from: [f32; 3] = std::array::from_fn(|k| now.eye[k] - before.eye[k]);
                for (r, row) in before.turn.iter().enumerate() {
                    for (c, v) in row.iter().enumerate() {
                        set(56 + r * 4 + c, *v);
                    }
                }
                for c in 0..3 {
                    set(56 + 12 + c, -(0..3).map(|i| from[i] * before.turn[i][c]).sum::<f32>());
                }
                let row = |m: usize, r: usize| [get(m + r * 4), get(m + r * 4 + 1), get(m + r * 4 + 2), get(m + r * 4 + 3)];
                let a: [[f32; 4]; 4] = std::array::from_fn(|r| row(56, r));
                let b: [[f32; 4]; 4] = std::array::from_fn(|r| row(72, r));
                for r in 0..4 {
                    for c in 0..4 {
                        set(104 + r * 4 + c, (0..4).map(|k| a[r][k] * b[k][c]).sum());
                    }
                }
            }
            FP_MOVED.fetch_add(1, Relaxed);
        }
    }
}

static FP_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FP_MOVED: AtomicU32 = AtomicU32::new(0);

/// First person is asked for (`VICTORY_VR_FP`, or a file `fp` written into
/// the probe's folder while playing): the numbers said with it (see
/// [`places`]; the first three were a place once, and are read past).
static FP_PLACE: Mutex<Option<[f32; 3]>> = Mutex::new(None);

/// What stands for numbers where none were said.
const FP_EYES: [f32; 3] = [0.0; 3];

/// Three numbers of a place; a fourth, if there, is how high the title's
/// frame is to be drawn, in degrees (wider than the title's own; 0 as the
/// title has it); a fifth and sixth a head to try it with.
fn places(text: &str) -> Option<[f32; 3]> {
    let v: Vec<f32> = text.split(',').filter_map(|v| v.trim().parse().ok()).collect();
    if v.len() >= 4 && v[3] > 0.0 {
        *OWN_FOV.lock().unwrap_or_else(|e| e.into_inner()) = Some((v[3].clamp(30.0, 140.0).to_radians(), 0.0));
    }
    if v.len() >= 6 {
        // For trying it with no headset: a head looking up by the fifth
        // number and to the left by the sixth, degrees.
        let (up, left) = (v[4].to_radians(), v[5].to_radians());
        let tilted = super::math::from_axes([1.0, 0.0, 0.0], [0.0, up.cos(), up.sin()], [0.0, -up.sin(), up.cos()], [0.0; 3]);
        let turned = super::math::from_axes([left.cos(), 0.0, -left.sin()], [0.0, 1.0, 0.0], [left.sin(), 0.0, left.cos()], [0.0; 3]);
        *FP_TRY.lock().unwrap_or_else(|e| e.into_inner()) = Some(super::math::mul(&turned, &tilted));
    }
    if v.len() == 3 {
        // Three numbers alone: no head is tried.
        *FP_TRY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    (v.len() >= 3).then(|| [v[0], v[1], v[2]])
}

/// A head to try first person with when there is no headset.
static FP_TRY: Mutex<Option<M34>> = Mutex::new(None);

/// How high the title's own frame is asked to be (radians) and its nearest
/// depth (metres; 0 as the title has it), by the title's own numbers:
/// `VICTORY_VR_FP_FOV=<degrees>[,<nearest>]`, the fourth number of a place,
/// or a file `fov` in the probe's folder. Where nothing is said, the title's
/// own stand (the thread that holds ours finds the place by trying, and has
/// been seen to hold another camera of the title's instead: the water and
/// the shadows then go and come).
static OWN_FOV: Mutex<Option<(f32, f32)>> = Mutex::new(None);

fn own_fov() -> Option<(f32, f32)> {
    static ASKED: OnceLock<Option<(f32, f32)>> = OnceLock::new();
    let asked = *ASKED.get_or_init(|| {
        let said = std::env::var("VICTORY_VR_FP_FOV").ok()?;
        let v: Vec<f32> = said.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        (!v.is_empty() && v[0] > 0.0).then(|| (v[0].clamp(30.0, 140.0).to_radians(), v.get(1).copied().unwrap_or(0.22)))
    });
    OWN_FOV.lock().unwrap_or_else(|e| e.into_inner()).or(asked)
}

fn fp_place() -> Option<[f32; 3]> {
    static ASKED: OnceLock<Option<[f32; 3]>> = OnceLock::new();
    let asked = *ASKED.get_or_init(|| std::env::var("VICTORY_VR_FP").ok().map(|v| places(&v).unwrap_or(FP_EYES)));
    FP_PLACE.lock().unwrap_or_else(|e| e.into_inner()).or(asked)
}

/// Once a frame: F11 turns first person on or off (it is on from the start
/// when `VICTORY_VR_FP` is set); so does a file `fp` appearing in the
/// probe's folder (it is removed), and with numbers in it first person is
/// on.
fn fp_keys() {
    static WAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // First person is the headset mode's: there it is on from the start
    // (unless `VICTORY_VR_FP=0`). With no headset the title's own view
    // stands, whatever is pressed (`VICTORY_VR_FP_FLAT=1`: for trying the
    // camera with no headset).
    static ALLOWED: OnceLock<bool> = OnceLock::new();
    let allowed = *ALLOWED.get_or_init(|| {
        let flat = std::env::var_os("VICTORY_VR_FP_FLAT").is_some_and(|v| v == "1");
        let asked = std::env::var("VICTORY_VR_FP").ok();
        let from_start = if super::on() { asked.as_deref() != Some("0") } else { flat && asked.as_deref().is_some_and(|v| v != "0") };
        if from_start {
            FP_PLACE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(asked.as_deref().and_then(places).unwrap_or(FP_EYES));
            FP_ON.store(true, Relaxed);
            tracing::info!("the headset mode: first person is on from the start");
        }
        super::on() || flat
    });
    if !allowed {
        return;
    }
    // SAFETY: a plain query of the keyboard.
    let down = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x7A) } < 0;
    let pressed = down && !WAS.swap(down, Relaxed);
    if !down {
        WAS.store(false, Relaxed);
    }
    let file = folder().map(|f| f.join("fp")).filter(|f| f.exists());
    let said = file.as_ref().map(|f| std::fs::read_to_string(f).unwrap_or_default());
    if let Some(file) = &file {
        let _ = std::fs::remove_file(file);
    }
    let put = said.as_deref().and_then(places);
    if let Some(put) = put {
        *FP_PLACE.lock().unwrap_or_else(|e| e.into_inner()) = Some(put);
        FP_ON.store(true, Relaxed);
    } else if pressed || said.is_some() {
        FP_PLACE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(FP_EYES);
        FP_ON.fetch_xor(true, Relaxed);
    } else {
        return;
    }
    tracing::info!(on = FP_ON.load(Relaxed), place = ?fp_place(), views_moved = FP_MOVED.swap(0, Relaxed), "the headset mode: first person");
}

/// A table's view of buffer memory, for the probe: the buffer's address in
/// title memory and its bytes (kind 3: bones may come that way).
pub(crate) fn seen_view(view: &crate::descriptor::View) {
    use crate::descriptor::View;
    if folder().is_none() {
        return;
    }
    let found = match view {
        View::Shader(r, _) | View::Unordered(r, _, _) => crate::resource::buffer_bytes(*r as crate::object::This).map(|(at, bytes)| (at as u64, bytes)),
        View::Placed(_, resource, desc) if resource[0] == 1 => {
            Some((u64::from(desc[10]) | u64::from(desc[11]) << 32, crate::resource::placed_bytes(resource).unwrap_or(0)))
        }
        _ => None,
    };
    if let Some((address, bytes)) = found {
        seen(address, bytes.min(u64::from(u32::MAX)) as u32, 3);
    }
}
