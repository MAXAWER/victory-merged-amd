//! (Local) The character's own arms, following the controllers.
//!
//! Once a frame and character the title turns the character's pose into the
//! matrices its skin is drawn with, in one function (0x4da5740 bytes into
//! its image, build 1.0.2.1): `rcx` is the character's pose object. In it:
//! a pointer to the pose (`+0`: 48 bytes a bone, by the bone's number: its
//! turn against its parent as four numbers, its place from the parent, its
//! size), a pointer to the matrix of what it belongs to (`+8`: the
//! character's own matrix, 0x40 bytes into the character), and a pointer to
//! the skeleton's data (`+0x18`: there, a pointer to the bones' tags and
//! numbers at `+0x20`, pairs of four-byte numbers, and to the bones'
//! parents at `+0x40`, two bytes a bone, 0xffff for the root).
//!
//! A breakpoint on the function's first instruction ([`super::trap`]) is
//! where the arms are put: for the character the title's camera follows,
//! while first person is on and the controllers are there, the turns of the
//! upper arms, forearms and hands are made those of arms that reach the
//! controllers (two bones and an elbow that bends down and out, the hand
//! turned as the controller is). Then the title goes on as ever: the skin,
//! the fingers and everything that hangs on the hands follow. The places
//! from the parents (the bones' lengths) are left as they are.
//!
//! The controllers are taken into the character's own axes (right, ahead,
//! up from its origin) from where the eyes were put ([`super::own`]): a
//! controller as far from the head in the room is as far from the eyes in
//! the world.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

/// Where the function that turns a pose into the skin's matrices begins,
/// from the title's image's start, and its first bytes.
const POSE_FN: usize = 0x4da_5740;
const BEGINS: [u8; 16] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x28];

/// The breakpoint is set.
static SET: AtomicBool = AtomicBool::new(false);
/// The character whose arms are ours (the one the title's camera follows).
static CHARACTER: AtomicUsize = AtomicUsize::new(0);
/// Poses seen for our character, and arms put, since the last word.
static SEEN: AtomicU32 = AtomicU32::new(0);
static PUT: AtomicU32 = AtomicU32::new(0);
/// What the arms are found by: the skeleton's data, and the four bones of
/// each arm (clavicle, upper arm, forearm, hand; left, then right), by
/// number.
static BONES: Mutex<Option<(usize, [[usize; 4]; 2])>> = Mutex::new(None);
/// The head bone's number in the skeleton whose data are known, and its
/// place from the character's origin (in the character's axes) as the
/// title's pose last had it, with when.
static HEAD_BONE: AtomicUsize = AtomicUsize::new(usize::MAX);
static HEAD_AT: Mutex<Option<([f32; 3], std::time::Instant)>> = Mutex::new(None);

/// The character whose arms are ours, as last known (also while it sits in
/// a vehicle the title's camera follows instead).
pub(super) fn character() -> usize {
    CHARACTER.load(Relaxed)
}

/// Where the character's head bone is from its origin, in its own axes
/// (right, ahead, up), as the title's pose had it in the last half second.
pub(super) fn head_bone() -> Option<[f32; 3]> {
    let kept = *HEAD_AT.lock().unwrap_or_else(|e| e.into_inner());
    kept.filter(|(_, when)| when.elapsed().as_secs_f32() < 0.5).map(|(at, _)| at)
}
/// For the log, once: the arms as the title had them and as they were put.
static NOTE: Mutex<Vec<String>> = Mutex::new(Vec::new());
static NOTED: AtomicU64 = AtomicU64::new(0);

/// A bone's tag: a 16-bit hash of its name, as the title's data keep it.
fn tag(name: &str) -> u32 {
    let mut h: u32 = 0;
    for c in name.bytes() {
        h = (h << 4).wrapping_add(u32::from(c.to_ascii_uppercase()));
        let x = h & 0xF000_0000;
        if x != 0 {
            h ^= x >> 24;
        }
        h &= !x;
    }
    h % 0xFE8F + 0x170
}

/// Whether the arms are put at all (`VICTORY_VR_ARMS=0`: they are not).
fn wanted() -> bool {
    static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| std::env::var("VICTORY_VR_ARMS").map_or(true, |v| v != "0"))
}

/// Once a frame of the title: the breakpoint kept while first person is on.
pub(super) fn keep(_folder: Option<&std::path::Path>) {
    let (base, size) = crate::port_descriptors::title_image();
    if base == 0 || size < POSE_FN + 64 {
        return;
    }
    let it = super::own::followed_character();
    if it != 0 {
        CHARACTER.store(it, Relaxed);
    }
    let on = (wanted() && super::camera::on()) || head_tried();
    if on && !SET.load(Relaxed) {
        let at = base + POSE_FN;
        // SAFETY: sixteen bytes of the title's image, which stays mapped.
        if unsafe { std::slice::from_raw_parts(at as *const u8, 16) } != BEGINS {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!("the headset mode: this build of the title makes its skins' matrices elsewhere; the arms are left alone"));
            return;
        }
        super::trap::set_run(2, at, Some(on_pose));
        let armed = super::trap::arm();
        SET.store(true, Relaxed);
        tracing::info!(armed, "the headset mode: the character's arms follow the controllers");
    } else if !on && SET.load(Relaxed) {
        super::trap::set(2, 0, None);
        super::trap::arm();
        SET.store(false, Relaxed);
    }
    static FRAMES: AtomicU32 = AtomicU32::new(0);
    if SET.load(Relaxed) && FRAMES.fetch_add(1, Relaxed) % 300 == 299 {
        let (seen, put) = (SEEN.swap(0, Relaxed), PUT.swap(0, Relaxed));
        tracing::info!(seen, put, "the headset mode: the character's arms (poses seen, arms put)");
    }
    let mut note = NOTE.lock().unwrap_or_else(|e| e.into_inner());
    for line in note.drain(..) {
        tracing::info!("the headset mode: the character's arms: {line}");
    }
}

/// The title's frame of animation, as its function that makes a skeleton's
/// numbers takes it: the values (vectors of four floats), and for every
/// bone twelve bytes of places in them (in floats from the values' start):
/// of the bone's place, its turn, its size.
struct Frame {
    values: usize,
    places: usize,
}

const TURN: usize = 2;
const SIZE: usize = 4;

impl Frame {
    /// Where the frame has a value of its own for the bone (`which`: 0 its
    /// place, [`TURN`], [`SIZE`]); none where it has not (all ones stand
    /// there, shared by every bone it does not move: the bone's own number
    /// from the skeleton's data is taken then).
    fn own(&self, bone: usize, which: usize) -> Option<*mut f32> {
        if self.values < 0x1_0000 || self.places < 0x1_0000 {
            return None;
        }
        let places = super::hunt::pointer(self.places + bone * 12)?;
        let index = (places >> (which * 8)) & 0x7fff;
        let at = self.values + index * 4;
        let (low, high) = (super::hunt::pointer(at)?, super::hunt::pointer(at + 8)?);
        (low != usize::MAX || high != usize::MAX).then_some(at as *mut f32)
    }
}

/// The head's bone is as large as it is, or next to nothing (`hidden`):
/// in the frame where the frame says the head's size itself, in the
/// skeleton's data otherwise (the bone's own size there: three ones, 0x20
/// bytes into the bone's 0x50 of the bones 0x28 bytes into the data).
fn head_sized(frame: &Frame, data: usize, head: usize, hidden: bool) {
    static SAID: AtomicU32 = AtomicU32::new(0);
    let say = |what: u32, line: &str| {
        if SAID.fetch_or(what, Relaxed) & what == 0 {
            NOTE.lock().unwrap_or_else(|e| e.into_inner()).push(line.into());
        }
    };
    let size = if hidden { 0.001f32 } else { 1.0 };
    if let Some(at) = frame.own(head, SIZE) {
        say(1, "the head's size is the title's frame's own: it is made small there");
        if hidden {
            // SAFETY: a vector of the title's frame, read just now.
            unsafe {
                for k in 0..3 {
                    at.add(k).write_unaligned(size);
                }
            }
        }
        return;
    }
    let (Some(bones_at), Some(count)) = (super::hunt::pointer(data + 0x28), super::hunt::pointer(data + 0x68).map(|v| (v >> 32) as u16 as usize)) else {
        return;
    };
    let at = bones_at + head * 0x50 + 0x20;
    if head >= count || !super::hunt::writable(at) {
        say(2, "the head's own size in the skeleton's data cannot be written: the head is left");
        return;
    }
    let p = at as *mut f32;
    // SAFETY: twelve bytes of memory that may be written, asked just now.
    let was: [f32; 3] = unsafe { std::array::from_fn(|k| p.add(k).read_unaligned()) };
    // Only what is three ones, or what we made of them.
    if !was.iter().all(|v| *v == 1.0 || (*v - 0.001).abs() < 1e-6) {
        say(4, "the head's own size in the skeleton's data is not where it was looked for: the head is left");
        return;
    }
    say(8, "the head's size is the skeleton's own: it is made small in the skeleton's data while the view is the head's");
    if was[0] != size {
        // SAFETY: as above.
        unsafe {
            for k in 0..3 {
                p.add(k).write_volatile(size);
            }
        }
    }
}

/// Whether the head is hidden (`VICTORY_VR_HEAD=0`: it is left).
fn head_hidden() -> bool {
    static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| std::env::var_os("VICTORY_VR_HEAD").is_none_or(|v| v != "0"))
}

/// For looking at the hidden head from outside: with no first person at all
/// (`VICTORY_VR_HEAD_TEST=1`).
fn head_tried() -> bool {
    static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| std::env::var_os("VICTORY_VR_HEAD_TEST").is_some_and(|v| v == "1"))
}

/// A bone's turn and place against its parent, from the pose.
fn local(pose: usize, bone: usize) -> (Quat, [f32; 3]) {
    let p = (pose + bone * 48) as *const f32;
    // SAFETY: the pose's 48 bytes for the bone (checked in range by the
    // caller).
    unsafe { (std::array::from_fn(|k| p.add(k).read_unaligned()), std::array::from_fn(|k| p.add(4 + k).read_unaligned())) }
}

/// A bone's turn and place from the character's origin: its parents' turns
/// and places put together.
fn model(pose: usize, parents: usize, bones: usize, bone: usize) -> Option<(Quat, [f32; 3])> {
    let mut chain = Vec::with_capacity(32);
    let mut b = bone;
    while b < bones && chain.len() < 64 {
        chain.push(b);
        // SAFETY: the parents' table, two bytes a bone.
        let parent = unsafe { ((parents + b * 2) as *const u16).read_unaligned() };
        if parent == 0xffff {
            break;
        }
        b = usize::from(parent);
    }
    if b >= bones {
        return None;
    }
    let (mut q, mut t) = ([0.0, 0.0, 0.0, 1.0], [0.0f32; 3]);
    for &b in chain.iter().rev() {
        let (lq, lt) = local(pose, b);
        let moved = q_rotate(q, lt);
        t = [t[0] + moved[0], t[1] + moved[1], t[2] + moved[2]];
        q = q_mul(q, lq);
    }
    let fine = q.iter().chain(&t).all(|v| v.is_finite());
    fine.then_some((q, t))
}

fn q_inverse(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

/// The bones of both arms in the skeleton whose data are at `data`.
fn arm_bones(data: usize, bones: usize) -> Option<[[usize; 4]; 2]> {
    {
        let known = BONES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((d, arms)) = *known
            && d == data
        {
            return Some(arms);
        }
    }
    // SAFETY: the data's table of tags and numbers: pairs of four-byte
    // numbers, read as far as the bones go.
    let table = unsafe { ((data + 0x20) as *const usize).read_unaligned() };
    if table < 0x1_0000 {
        return None;
    }
    let number = |name: &str| -> Option<usize> {
        let want = tag(name);
        (0..4096).find_map(|k| {
            // SAFETY: as above.
            let (t, n) = unsafe { (((table + k * 8) as *const u32).read_unaligned(), ((table + k * 8 + 4) as *const u32).read_unaligned()) };
            (t == want && (n as usize) < bones).then_some(n as usize)
        })
    };
    let side = |s: &str| -> Option<[usize; 4]> { Some([number(&format!("SKEL_{s}_Clavicle"))?, number(&format!("SKEL_{s}_UpperArm"))?, number(&format!("SKEL_{s}_Forearm"))?, number(&format!("SKEL_{s}_Hand"))?]) };
    let arms = [side("L")?, side("R")?];
    if let Some(head) = number("SKEL_Head") {
        HEAD_BONE.store(head, Relaxed);
    }
    *BONES.lock().unwrap_or_else(|e| e.into_inner()) = Some((data, arms));
    tracing::info!(data = format_args!("{data:#x}"), ?arms, "the headset mode: the character's arms: the skeleton's arm bones");
    Some(arms)
}

/// Where in the character's axes (right, ahead, up from its origin) the
/// controllers' wrists are, and how the controllers are turned there; none
/// where the eyes or the controllers are not known.
fn targets(it: usize) -> Option<[Option<([f32; 3], [[f32; 3]; 3])>; 2]> {
    let eyes = super::own::eyes_put()?;
    let hands = super::camera::hands();
    let m = super::hunt::floats16(it + 0x40)?;
    let rows = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
    let origin = super::own::in_cell([m[12], m[13], m[14]], m[15].to_bits(), eyes.cell);
    let head = [eyes.head[0][3], eyes.head[1][3], eyes.head[2][3]];
    // Room to world: the room's axes in the world are the rows of `room`.
    let to_world = |v: [f32; 3]| -> [f32; 3] { std::array::from_fn(|c| (0..3).map(|k| v[k] * eyes.room[k][c]).sum()) };
    let to_model = |w: [f32; 3]| -> [f32; 3] { std::array::from_fn(|r| (0..3).map(|c| w[c] * rows[r][c]).sum()) };
    let wrist = wrist_offset();
    Some(hands.map(|hand| {
        let hand = hand?;
        // The wrist: a little behind the controller's middle, in its own axes.
        let at: [f32; 3] = std::array::from_fn(|k| hand[k][3] + (0..3).map(|j| hand[k][j] * wrist[j]).sum::<f32>());
        let from_head: [f32; 3] = std::array::from_fn(|k| at[k] - head[k]);
        let world = to_world(from_head);
        let place = to_model(std::array::from_fn(|k| eyes.at[k] + world[k] - origin[k]));
        // The controller's axes (columns) in the character's axes.
        let axes: [[f32; 3]; 3] = std::array::from_fn(|j| to_model(to_world([hand[0][j], hand[1][j], hand[2][j]])));
        // As rows of a matrix whose columns are the axes.
        let turn: [[f32; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| axes[c][r]));
        if NOTED.load(Relaxed) % 300 < 2 {
            let r3 = |v: [f32; 3]| v.map(|x| (x * 100.0).round() / 100.0);
            NOTE.lock().unwrap_or_else(|e| e.into_inner()).push(format!(
                "a wrist from the head in the room {:?}; the eyes from the origin {:?}; the eyes in the world {:?} cell {:#x}; the origin {:?}",
                r3(from_head),
                r3(to_model(std::array::from_fn(|k| eyes.at[k] - origin[k]))),
                r3(eyes.at),
                eyes.cell,
                r3(origin)
            ));
        }
        Some((place, turn))
    }))
}

/// Where the wrist is from the controller's middle, in its own axes
/// (`VICTORY_VR_ARM_WRIST=<x>,<y>,<z>`, metres; z is back towards the arm).
fn wrist_offset() -> [f32; 3] {
    static ASKED: std::sync::OnceLock<[f32; 3]> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| {
        let v: Vec<f32> = std::env::var("VICTORY_VR_ARM_WRIST").unwrap_or_default().split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() == 3 { [v[0], v[1], v[2]] } else { [0.0, -0.01, 0.09] }
    })
}

/// How the hand bone stands in a controller held as a hand holds it: the
/// hand's axes as the controller's axes (x right, y up, z back), signed.
/// The title's right hand has x along the fingers, y on the thumb's side and
/// z out of its back (seen in an arm that hangs: x down, y ahead, z out to
/// the right): in a hand round a controller, the fingers go where it
/// points, the thumb up, the back out (`VICTORY_VR_ARM_HAND=<x>,<y>,<z>`,
/// each one of x, -x, y, -y, z, -z, for the right hand); the left hand is
/// its mirror image.
fn hand_axes(right: bool) -> [[f32; 3]; 3] {
    static ASKED: std::sync::OnceLock<[[f32; 3]; 3]> = std::sync::OnceLock::new();
    let r = *ASKED.get_or_init(|| {
        let said = std::env::var("VICTORY_VR_ARM_HAND").unwrap_or_else(|_| "-z,y,x".into());
        let axis = |s: &str| -> Option<[f32; 3]> {
            let (sign, name) = if let Some(n) = s.trim().strip_prefix('-') { (-1.0, n) } else { (1.0, s.trim()) };
            let k = match name {
                "x" => 0,
                "y" => 1,
                "z" => 2,
                _ => return None,
            };
            let mut v = [0.0; 3];
            v[k] = sign;
            Some(v)
        };
        let v: Vec<[f32; 3]> = said.split(',').filter_map(axis).collect();
        if v.len() == 3 { [v[0], v[1], v[2]] } else { [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]] }
    });
    if right {
        r
    } else {
        // The mirror image across the controller's own x, kept right-handed.
        let m = |a: [f32; 3]| [-a[0], a[1], a[2]];
        let (x, y) = (m(r[0]), m(r[1]));
        [x, y, [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]]]
    }
}

/// The title is about to turn a pose into its skin's matrices: `rcx` the
/// pose object.
fn on_pose(_k: usize, _at: usize, r: &mut super::trap::CONTEXT) {
    let object = r.Rcx as usize;
    let it = CHARACTER.load(Relaxed);
    if object < 0x1_0000 || it == 0 || !(super::camera::on() || head_tried()) {
        return;
    }
    // SAFETY: the pose object the title hands its own function: pointers
    // and numbers at the offsets read.
    let (pose, belongs, data, bones) = unsafe {
        (
            (object as *const usize).read_unaligned(),
            ((object + 8) as *const usize).read_unaligned(),
            ((object + 0x18) as *const usize).read_unaligned(),
            ((object + 0x1d0) as *const u32).read_unaligned() as usize,
        )
    };
    if belongs != it + 0x40 || pose < 0x1_0000 || data < 0x1_0000 || !(32..2048).contains(&bones) {
        return;
    }
    SEEN.fetch_add(1, Relaxed);
    // SAFETY: the data's pointer to the parents' table.
    let parents = unsafe { ((data + 0x40) as *const usize).read_unaligned() };
    if parents < 0x1_0000 {
        return;
    }
    let Some(arms) = arm_bones(data, bones) else {
        return;
    };
    let head = HEAD_BONE.load(Relaxed);
    if head < bones
        && let Some((_, at)) = model(pose, parents, bones, head)
        && at.iter().all(|v| v.abs() < 3.0)
    {
        *HEAD_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some((at, std::time::Instant::now()));
    }
    // The title's function makes the skeleton's own numbers anew from its
    // frame of animation (its second argument: vectors of four floats; its
    // third: for every bone three places in them, of the bone's place, turn
    // and size; a vector of all ones: the bone's own, from the skeleton's
    // data). What is put in the skeleton's own numbers here is written
    // over: the arms' turns and the head's size go into the frame.
    let frame = Frame { values: r.Rdx as usize, places: r.R8 as usize };
    // The skeleton's numbers stand by the bones' own numbers (none left out).
    // SAFETY: the pose object's count of the numbers kept.
    let kept = unsafe { ((object + 0x1d8) as *const u32).read_unaligned() } as usize;
    let in_place = |bone: usize| {
        let mut b = bone;
        for _ in 0..64 {
            if super::hunt::pointer(pose + kept * 96 + 0x30 + b * 2).map(|v| v as u16 as usize) != Some(b) {
                return false;
            }
            // SAFETY: the parents' table, in range.
            let parent = unsafe { ((parents + b * 2) as *const u16).read_unaligned() } as usize;
            if parent >= bones {
                return true;
            }
            b = parent;
        }
        false
    };
    // In first person the eyes stand in the head: the head is not drawn
    // (its bone is made next to nothing, and the skin and hair on it with
    // it: the title brings all that hangs on a bone that small to the
    // bone's own place). In a scene of the title's own it is drawn.
    if head < bones {
        let hidden = head_hidden() && (head_tried() || (super::camera::on() && super::camera::ours()));
        head_sized(&frame, data, head, hidden);
    }
    if !super::camera::on() {
        return;
    }
    let Some(mut targets) = targets(it) else {
        return;
    };
    // For checking the arms alone: the wrists at a fixed place in the
    // character's axes (`VICTORY_VR_ARM_TEST=<right>,<ahead>,<up>` for the
    // right one, the left one mirrored), the hands turned as the controllers.
    static TEST: std::sync::OnceLock<Option<[f32; 3]>> = std::sync::OnceLock::new();
    if let Some(t) = *TEST.get_or_init(|| {
        let v: Vec<f32> = std::env::var("VICTORY_VR_ARM_TEST").unwrap_or_default().split(',').filter_map(|x| x.trim().parse().ok()).collect();
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    }) {
        for (side, target) in targets.iter_mut().enumerate() {
            if let Some((wrist, _)) = target {
                *wrist = [if side == 1 { t[0] } else { -t[0] }, t[1], t[2]];
            }
        }
    }
    for (side, (bone, target)) in arms.iter().zip(targets).enumerate() {
        let Some((wrist, turn)) = target else {
            continue;
        };
        let right = side == 1;
        let [clavicle, upper, fore, hand] = *bone;
        let (Some(clav), Some(up), Some(fo), Some(ha)) = (model(pose, parents, bones, clavicle), model(pose, parents, bones, upper), model(pose, parents, bones, fore), model(pose, parents, bones, hand)) else {
            continue;
        };
        let arm = Arm { turns: [up.0, fo.0, ha.0], places: [up.1, fo.1, ha.1] };
        // A pose that is not an arm's (a frame between two of the title's
        // states): left alone.
        let apart = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let (upper_len, fore_len) = (apart(up.1, fo.1), apart(fo.1, ha.1));
        if !(0.12..0.6).contains(&upper_len) || !(0.12..0.6).contains(&fore_len) || !wrist.iter().all(|v| v.is_finite() && v.abs() < 3.0) {
            continue;
        }
        // The elbow bends down, out to its side and a little back.
        let pole = [if right { 0.5 } else { -0.5 }, -0.3, -1.0];
        // The hand turned as the controller is: its axes from the
        // controller's.
        let h = hand_axes(right);
        let axes: [[f32; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|c| (0..3).map(|j| turn[c][j] * h[i][j]).sum()));
        let hand_turn = q_of(std::array::from_fn(|rw| std::array::from_fn(|c| axes[c][rw])));
        let put = reach(&arm, wrist, pole, hand_turn);
        // Back to turns against the parents.
        let locals = [q_mul(q_inverse(clav.0), put.turns[0]), q_mul(q_inverse(put.turns[0]), put.turns[1]), q_mul(q_inverse(put.turns[1]), put.turns[2])];
        if !locals.iter().flatten().all(|v| v.is_finite()) {
            continue;
        }
        // Into the title's frame of animation, where it has the three
        // bones' turns (it has: arms are always moved by it).
        let (Some(a), Some(b), Some(c)) = (frame.own(upper, TURN), frame.own(fore, TURN), frame.own(hand, TURN)) else {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                NOTE.lock().unwrap_or_else(|e| e.into_inner()).push("the title's frame has no turn of its own for an arm's bone: the arm is left".into());
            }
            continue;
        };
        if ![clavicle, upper, fore, hand].into_iter().all(in_place) {
            continue;
        }
        for (p, q) in [a, b, c].into_iter().zip(locals) {
            // SAFETY: a vector of the title's frame, read just now.
            unsafe {
                for (k, v) in q.iter().enumerate() {
                    p.add(k).write_unaligned(*v);
                }
            }
        }
        PUT.fetch_add(1, Relaxed);
        if NOTED.fetch_add(1, Relaxed) % 300 < 2 {
            let r3 = |v: [f32; 3]| v.map(|x| (x * 100.0).round() / 100.0);
            NOTE.lock().unwrap_or_else(|e| e.into_inner()).push(format!(
                "{} arm: shoulder {:?} elbow {:?} wrist {:?} -> target {:?}, elbow {:?}, wrist {:?}",
                if right { "right" } else { "left" },
                r3(up.1),
                r3(fo.1),
                r3(ha.1),
                r3(wrist),
                r3(put.places[1]),
                r3(put.places[2])
            ));
        }
    }
}

/// A turn as four numbers (x, y, z, w), as the title keeps it.
pub(super) type Quat = [f32; 4];

pub(super) fn q_mul(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

pub(super) fn q_rotate(q: Quat, v: [f32; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let c = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let t = c(u, v).map(|x| 2.0 * x);
    let ut = c(u, t);
    std::array::from_fn(|k| v[k] + q[3] * t[k] + ut[k])
}

fn q_unit(q: Quat) -> Quat {
    let l = q.iter().map(|x| x * x).sum::<f32>().sqrt();
    if l > 1e-8 { q.map(|x| x / l) } else { [0.0, 0.0, 0.0, 1.0] }
}

/// The shortest turn that brings the direction `a` onto `b` (both of length
/// one).
pub(super) fn q_between(a: [f32; 3], b: [f32; 3]) -> Quat {
    let d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let c = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    if d < -0.9999 {
        // Opposite: half a turn about any axis at right angles to `a`.
        let o = if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let axis = [a[1] * o[2] - a[2] * o[1], a[2] * o[0] - a[0] * o[2], a[0] * o[1] - a[1] * o[0]];
        return q_unit([axis[0], axis[1], axis[2], 0.0]);
    }
    q_unit([c[0], c[1], c[2], 1.0 + d])
}

/// The turn of a frame whose axes (columns, as `m[row][column]`) are given.
pub(super) fn q_of(m: [[f32; 3]; 3]) -> Quat {
    let t = m[0][0] + m[1][1] + m[2][2];
    let q = if t > 0.0 {
        let s = (t + 1.0).sqrt() * 2.0;
        [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, 0.25 * s]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        [0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s, (m[2][1] - m[1][2]) / s]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        [(m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s, (m[0][2] - m[2][0]) / s]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        [(m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s, (m[1][0] - m[0][1]) / s]
    };
    q_unit(q)
}

/// One arm as the title has it from the character's origin: the turn and
/// the place of the upper arm (at the shoulder), the forearm (at the
/// elbow) and the hand (at the wrist).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Arm {
    pub turns: [Quat; 3],
    pub places: [[f32; 3]; 3],
}

/// The arm brought to reach `wrist` (as far as it can), its elbow bent
/// towards `pole` (a direction from the shoulder), the hand turned to
/// `hand`. The upper arm and the forearm keep their lengths and their twist
/// as near as the shortest turns leave them.
pub(super) fn reach(arm: &Arm, wrist: [f32; 3], pole: [f32; 3], hand: Quat) -> Arm {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let len = |a: [f32; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let norm = |a: [f32; 3]| {
        let l = len(a).max(1e-6);
        a.map(|x| x / l)
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let [s, e0, w0] = arm.places;
    let (a, b) = (len(sub(e0, s)), len(sub(w0, e0)));
    let to = sub(wrist, s);
    // (Never a panic here: this runs in a breakpoint's handler.)
    let (lo, hi) = ((a - b).abs() + 1e-3, (a + b - 1e-3).max((a - b).abs() + 2e-3));
    let d = len(to).max(lo).min(hi);
    let u = norm(to);
    // Where along the line to the wrist the elbow stands, and how far off it.
    let x = (a * a - b * b + d * d) / (2.0 * d);
    let h = (a * a - x * x).max(0.0).sqrt();
    let p = {
        let off = sub(pole, u.map(|v| v * dot(pole, u)));
        let was = sub(sub(e0, s), u.map(|v| v * dot(sub(e0, s), u)));
        if len(off) > 1e-4 { norm(off) } else { norm(was) }
    };
    let elbow: [f32; 3] = std::array::from_fn(|k| s[k] + u[k] * x + p[k] * h);
    let reached: [f32; 3] = std::array::from_fn(|k| s[k] + u[k] * d);
    let upper = q_between(norm(sub(e0, s)), norm(sub(elbow, s)));
    let fore_before = q_rotate(upper, norm(sub(w0, e0)));
    let fore = q_mul(q_between(fore_before, norm(sub(reached, elbow))), upper);
    Arm { turns: [q_unit(q_mul(upper, arm.turns[0])), q_unit(q_mul(fore, arm.turns[1])), q_unit(hand)], places: [s, elbow, reached] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-3)
    }

    #[test]
    fn an_arm_reaches_and_keeps_its_lengths() {
        // Hanging down from a shoulder at the origin: elbow 0.3 m, wrist 0.55 m down.
        let id = [0.0, 0.0, 0.0, 1.0];
        let arm = Arm { turns: [id; 3], places: [[0.0, 0.0, 0.0], [0.0, 0.0, -0.3], [0.0, 0.0, -0.55]] };
        // Reach ahead and a little up, elbow down.
        let r = reach(&arm, [0.0, 0.4, 0.1], [0.0, 0.0, -1.0], id);
        let len = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        assert!((len(r.places[0], r.places[1]) - 0.3).abs() < 1e-3);
        assert!((len(r.places[1], r.places[2]) - 0.25).abs() < 1e-3);
        assert!(close(r.places[2], [0.0, 0.4, 0.1]), "{:?}", r.places[2]);
        assert!(r.places[1][2] < 0.0, "the elbow goes down: {:?}", r.places[1]);
        // The bones' own directions turned with them: the upper arm's down
        // (its axis before) now points at the elbow.
        let dir = q_rotate(r.turns[0], [0.0, 0.0, -1.0]);
        let want = r.places[1].map(|v| v / 0.3);
        assert!(close(dir, want), "{dir:?} {want:?}");
        let fore = q_rotate(r.turns[1], [0.0, 0.0, -1.0]);
        let want = [0, 1, 2].map(|k| (r.places[2][k] - r.places[1][k]) / 0.25);
        assert!(close(fore, want), "{fore:?} {want:?}");
        // Too far: as far as it goes, straight.
        let far = reach(&arm, [0.0, 2.0, 0.0], [0.0, 0.0, -1.0], id);
        assert!((len(far.places[0], far.places[2]) - 0.55).abs() < 2e-3);
    }

    #[test]
    fn a_frame_and_its_turn_agree() {
        // A quarter turn about up (z): x goes to y.
        let q = q_of([[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
        assert!(close(q_rotate(q, [1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]), "{q:?}");
        assert!(close(q_rotate(q_between([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]));
    }
}
