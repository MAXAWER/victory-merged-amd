//! (Local) The hunt for the title's own camera numbers in its memory.
//!
//! Moving the camera's matrices on their way to the card ([`super::camera`])
//! moves the picture, but the title's CPU still decides what is in view by
//! its own camera: with a wider frame, or a head turned away, water and far
//! land are missing. So the numbers the title makes its projection from have
//! to be found where it keeps them, and changed there.
//!
//! When a file `hunt` appears in the probe's folder
//! (`VICTORY_VR_CAMERA_PROBE`), a thread reads all memory the process may
//! write for floats that could be the projection's source (its two scales,
//! their inverses, the angles in radians and degrees, whole and half), twice,
//! and keeps the places that held still; then it changes each for a few
//! frames and looks at the projection the title gives the card next
//! ([`saw`]): a place whose change shows there is upstream of it. What it
//! finds is written to `hunt.txt` beside. A wrong place changed can upset the
//! title: this is for looking, in a run made for it.

use std::io::Write;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// The main view's projection as the title last gave it to the card (bits
/// of `f32`s), what it is when nothing is changed, and the title's frames.
static SEEN: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
static FRAMES: AtomicU64 = AtomicU64::new(0);
/// The camera's place in the world as the title last gave it to the card.
static PLACE: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

/// The views with a perspective that this frame's draws have named so far:
/// their scales and the camera's place (as bits), and how many times.
static VIEWS: std::sync::Mutex<Vec<([u32; 5], u32)>> = std::sync::Mutex::new(Vec::new());

/// A view's projection as the title wrote it (before anything of ours), and
/// its camera's place. A frame has several (the picture's own, the water's
/// mirror...): the one most draws name is the main one.
pub(super) fn saw(sx: f32, sy: f32, place: [f32; 3]) {
    let key = [sx.to_bits(), sy.to_bits(), place[0].to_bits(), place[1].to_bits(), place[2].to_bits()];
    let mut views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = views.iter().position(|(k, _)| *k == key) {
        views[at].1 += 1;
    } else if views.len() < 64 {
        views.push((key, 1));
    }
}

/// A frame of the title is over: its main view is the one seen.
pub(super) fn frame() {
    FRAMES.fetch_add(1, Relaxed);
    let mut views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((key, _)) = views.iter().max_by_key(|(_, times)| *times) {
        SEEN[0].store(key[0], Relaxed);
        SEEN[1].store(key[1], Relaxed);
        for (to, v) in PLACE.iter().zip(&key[2..]) {
            to.store(*v, Relaxed);
        }
    }
    views.clear();
}

/// The camera's place of the frame before's main view (the view most of
/// its draws named); none before the first frame.
pub(super) fn main_place() -> Option<[f32; 3]> {
    (SEEN[0].load(Relaxed) != 0).then(|| std::array::from_fn(|k| f32::from_bits(PLACE[k].load(Relaxed))))
}

/// The main view's projection numbers (x, y: the cotangents of half its
/// width and height), as the title last drew it; none before.
pub(super) fn main_lens() -> Option<(f32, f32)> {
    let (sx, sy) = seen();
    (sx > 0.1 && sy > 0.1 && sx.is_finite() && sy.is_finite()).then_some((sx, sy))
}

fn seen() -> (f32, f32) {
    (f32::from_bits(SEEN[0].load(Relaxed)), f32::from_bits(SEEN[1].load(Relaxed)))
}

/// Memory the process has committed and may read: (start, bytes), below
/// `end`, leaving out images, guarded pages and write-combined memory.
fn regions(start: usize, end: usize) -> Vec<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_READONLY, PAGE_READWRITE, VirtualQuery};
    let mut found = Vec::new();
    let mut at = start.max(0x10000);
    while at < end {
        // SAFETY: plain data for the query to fill; a query of our own space.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (base, size) = (info.BaseAddress as usize, info.RegionSize);
        if info.State == MEM_COMMIT && info.Type != MEM_IMAGE && (info.Protect == PAGE_READWRITE || info.Protect == PAGE_READONLY) {
            found.push((base, size));
        }
        at = base + size.max(0x1000);
    }
    found
}

/// Whether `[at, at + 4)` is still committed and readable.
fn readable(at: usize) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READONLY, PAGE_READWRITE, VirtualQuery};
    // SAFETY: as in `regions`.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let asked = unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    asked != 0 && info.State == MEM_COMMIT && (info.Protect == PAGE_READWRITE || info.Protect == PAGE_READONLY)
}

/// Memory read through the kernel: no fault where it has gone meanwhile.
fn read(at: usize, into: &mut [u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut done = 0usize;
    // SAFETY: a read of our own process into a buffer of ours.
    unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, into.as_mut_ptr().cast(), into.len(), &mut done) != 0 && done == into.len() }
}

/// Whether the memory at `at` is there and may be written.
pub(super) fn writable(at: usize) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery};
    // SAFETY: plain data for the query to fill.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a query of our own address space into a struct of ours.
    let asked = unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    at >= 0x1_0000 && asked != 0 && info.State == MEM_COMMIT && info.Protect == PAGE_READWRITE
}

/// A place of the title's at `at`: three floats, and the fourth's bits (its
/// grid cell). None where the memory is gone.
pub(super) fn placed(at: usize) -> Option<([f32; 3], u32)> {
    let mut b = [0u8; 16];
    let f = |k: usize, b: &[u8; 16]| f32::from_le_bytes([b[k * 4], b[k * 4 + 1], b[k * 4 + 2], b[k * 4 + 3]]);
    read(at, &mut b).then(|| ([f(0, &b), f(1, &b), f(2, &b)], u32::from_le_bytes([b[12], b[13], b[14], b[15]])))
}

/// A pointer of the title's kept at `at`.
pub(super) fn pointer(at: usize) -> Option<usize> {
    let mut b = [0u8; 8];
    read(at, &mut b).then(|| u64::from_le_bytes(b) as usize)
}

/// Sixteen floats of the title's at `at` (a matrix).
pub(super) fn floats16(at: usize) -> Option<[f32; 16]> {
    let mut b = [0u8; 64];
    (at >= 0x10000 && read(at, &mut b)).then(|| std::array::from_fn(|k| f32::from_le_bytes([b[k * 4], b[k * 4 + 1], b[k * 4 + 2], b[k * 4 + 3]])))
}

fn float_at(at: usize) -> Option<f32> {
    let mut b = [0u8; 4];
    read(at, &mut b).then(|| f32::from_le_bytes(b))
}

/// A float written where the title may have watched pages: as a plain write
/// (the watch takes it as the title's own), if the place is still there.
fn put(at: usize, v: f32) {
    if readable(at) {
        // SAFETY: four bytes of committed memory asked about just now.
        unsafe { (at as *mut f32).write_volatile(v) };
    }
}

/// Every place (on four bytes) whose float is within a hundred-thousandth of
/// one of `wanted`: (address, which).
fn scan(wanted: &[f32], most: usize) -> Vec<(usize, usize)> {
    scan_in(0, 0x7000_0000_0000, wanted, most, &|_| true)
}

/// As [`scan`], between two addresses, keeping the places `keep` takes (it
/// is asked at once, while what is beside the place is still what it was).
fn scan_in(start: usize, end: usize, wanted: &[f32], most: usize, keep: &dyn Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let ranges: Vec<(f32, f32)> = wanted.iter().map(|w| (w * (1.0 - 1e-5), w * (1.0 + 1e-5))).collect();
    scan_ranges(start, end, &ranges, most, keep)
}

/// As [`scan_in`], for floats between two (positive) bounds each.
fn scan_ranges(start: usize, end: usize, wanted: &[(f32, f32)], most: usize, keep: &dyn Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    // (A float's bits go up with its size, below zero too: a range below
    // zero is looked for by the bits of its two ends the other way round.)
    let ranges: Vec<(u32, u32, usize)> = wanted
        .iter()
        .enumerate()
        .map(|(i, &(lo, hi))| if lo.max(hi) < 0.0 { (lo.max(hi).to_bits(), lo.min(hi).to_bits(), i) } else { (lo.min(hi).max(0.0).to_bits(), lo.max(hi).to_bits(), i) })
        .collect();
    for (base, size) in regions(start, end) {
        // A page at a time, asked again: memory goes while we read.
        for page in (base..base + size).step_by(0x10000) {
            let len = 0x10000.min(base + size - page);
            let mut bytes = [0u8; 0x10000];
            if !read(page, &mut bytes[..len]) {
                continue;
            }
            for (k, w) in bytes[..len].chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).enumerate() {
                // Positive floats order as their bits do.
                for &(lo, hi, which) in &ranges {
                    if w >= lo && w <= hi && keep(page + k * 4) {
                        found.push((page + k * 4, which));
                    }
                }
            }
            if found.len() >= most {
                return found;
            }
        }
    }
    found
}

/// The hunt, on a thread of its own; `folder` takes `hunt.txt`.
pub(super) fn start(folder: &'static std::path::Path) {
    let _ = std::thread::Builder::new().name("victory-vr-hunt".into()).spawn(move || {
        let mut out = Vec::new();
        let (sx, sy) = seen();
        if sx <= 0.0 || sy <= 0.0 {
            let _ = std::fs::write(folder.join("hunt.txt"), "no projection seen yet\n");
            return;
        }
        let names = ["sy", "1/sy", "fov rad", "fov deg", "half rad", "half deg", "sx", "1/sx", "hfov rad", "hfov deg", "half hfov rad", "half hfov deg"];
        let (v, h) = ((1.0 / sy).atan(), (1.0 / sx).atan());
        let wanted = [sy, 1.0 / sy, 2.0 * v, (2.0 * v).to_degrees(), v, v.to_degrees(), sx, 1.0 / sx, 2.0 * h, (2.0 * h).to_degrees(), h, h.to_degrees()];
        let _ = writeln!(out, "projection seen: sx {sx} sy {sy}; looking for {wanted:?}");
        let started = std::time::Instant::now();
        let first = scan(&wanted, 400_000);
        std::thread::sleep(std::time::Duration::from_millis(700));
        // Still there, and the same, after some frames: not the ring the
        // title writes each frame's constants into.
        let held: Vec<(usize, usize)> = first
            .iter()
            .copied()
            .filter(|&(at, which)| {
                float_at(at).is_some_and(|now| (now - wanted[which]).abs() <= wanted[which].abs() * 1e-5)
            })
            .collect();
        let mut by = [0usize; 12];
        for &(_, which) in &held {
            by[which] += 1;
        }
        let _ = writeln!(out, "{} places at first, {} held still, in {:.1} s; by kind: {:?}", first.len(), held.len(), started.elapsed().as_secs_f32(), names.iter().zip(by).collect::<Vec<_>>());
        let _ = std::fs::write(folder.join("hunt_scan.txt"), &out);
        // A group of places changed for three frames: does the title's
        // projection follow? Then its halves, down to single places.
        let follows = |group: &[(usize, usize)]| -> Option<(f32, f32)> {
            let was: Vec<Option<f32>> = group.iter().map(|&(at, _)| float_at(at)).collect();
            let from = FRAMES.load(Relaxed);
            let until = std::time::Instant::now() + std::time::Duration::from_millis(1500);
            let mut followed = None;
            while FRAMES.load(Relaxed) < from + 5 && std::time::Instant::now() < until {
                for (&(at, which), was) in group.iter().zip(&was) {
                    if let Some(was) = was {
                        // Towards a wider frame: a smaller scale, a larger angle.
                        put(at, if matches!(which, 0 | 6) { was * 0.7 } else { was * 1.3 });
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
                let (nx, ny) = seen();
                if FRAMES.load(Relaxed) >= from + 2 && ((ny - sy).abs() > sy * 0.06 || (nx - sx).abs() > sx * 0.06) {
                    followed = Some((nx, ny));
                }
            }
            for (&(at, _), was) in group.iter().zip(&was) {
                if let Some(was) = was {
                    put(at, *was);
                }
            }
            // The title's own values back before the next try.
            let from = FRAMES.load(Relaxed);
            let until = std::time::Instant::now() + std::time::Duration::from_millis(1500);
            while FRAMES.load(Relaxed) < from + 3 && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            followed
        };
        // Of the places that held, those with more of a camera beside
        // them: its place in the world, the picture's shape, the nearest
        // depth. Those are tried one at a time (many at once upset the
        // title), the likeliest first.
        let place: [f32; 3] = std::array::from_fn(|k| f32::from_bits(PLACE[k].load(Relaxed)));
        let mut likely: Vec<(u8, usize, usize)> = Vec::new();
        for &(at, which) in &held {
            let mut around = [0u8; 2048];
            let from = (at & !3).saturating_sub(1024);
            if !read(from, &mut around) {
                continue;
            }
            let floats: Vec<f32> = around.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            let has = |want: f32, by: f32| floats.iter().any(|f| (f - want).abs() <= by);
            let placed = has(place[0], 0.6) && has(place[1], 0.6) && place[0].abs() > 1.0;
            let shaped = has(16.0 / 9.0, 1e-4);
            let nearest = has(0.05, 1e-7);
            let rank = match (placed, shaped, nearest) {
                (true, _, _) => 0,
                (false, true, true) => 1,
                (false, true, false) => 2,
                (false, false, true) => 3,
                _ => continue,
            };
            likely.push((rank, at, which));
        }
        likely.sort();
        let mut by_rank = [0usize; 4];
        for &(rank, ..) in &likely {
            by_rank[usize::from(rank)] += 1;
        }
        let _ = writeln!(out, "the camera's place {place:?}; likely places: {} (with the camera's place beside {}, shape and nearest {}, shape {}, nearest {})", likely.len(), by_rank[0], by_rank[1], by_rank[2], by_rank[3]);
        let _ = std::fs::write(folder.join("hunt_scan.txt"), &out);
        let mut hits = 0;
        let mut tries = 0;
        for &(rank, at, which) in likely.iter().take(260) {
            tries += 1;
            let Some((nx, ny)) = follows(&[(at, which)]) else {
                continue;
            };
            hits += 1;
            let around: Vec<f32> = (-8..16).filter_map(|k| float_at((at as isize + k * 4) as usize)).collect();
            let _ = writeln!(out, "FOLLOWED {at:#x} ({}, rank {rank}): the projection became sx {nx} sy {ny}; floats from -32: {around:?}", names[which]);
            let _ = std::fs::write(folder.join("hunt_scan.txt"), &out);
            if hits >= 8 {
                break;
            }
        }
        let _ = writeln!(out, "{hits} places the projection follows, in {tries} tries");
        for &(at, which) in held.iter().take(60) {
            let _ = writeln!(out, "held {at:#x} {}", names[which]);
        }
        let _ = std::fs::write(folder.join("hunt.txt"), out);
        tracing::info!(hits, "the camera hunt is over: hunt.txt");
    });
}

/// Where the title keeps its camera's field of view (found by the hunt): a
/// run of floats `nearest, farthest, degrees, shape` (0.05, 10000, 49.55,
/// 1.7778 while playing on foot), the same four again, then the tangents of
/// half the width and half the height. The address is of the first
/// `degrees`; 0 not found yet, 1 being looked for.
static FOV_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// How high the title's own frame is asked to be: bits of an `f32` of
/// degrees, 0 as the title has it.
static FOV_ASKED: AtomicU32 = AtomicU32::new(0);
/// The nearest depth asked for with it, metres (bits; 0 the title's own).
static NEAR_ASKED: AtomicU32 = AtomicU32::new(0);

/// Whether the camera's numbers stand at `at` (the address of the degrees);
/// `found`: it was found there before, and only has to be there still (the
/// degrees may be ours by now, and the tangents the title's own).
fn is_camera(at: usize, found: bool) -> bool {
    let mut b = [0u8; 40];
    if at < 8 || !read(at - 8, &mut b) {
        return false;
    }
    let f: [f32; 10] = std::array::from_fn(|k| f32::from_le_bytes([b[k * 4], b[k * 4 + 1], b[k * 4 + 2], b[k * 4 + 3]]));
    let [near, far, degrees, shape, near2, far2, degrees2, shape2, half_wide, half_high] = f;
    (0.001..=2.0).contains(&near)
        && far >= 50.0
        && (5.0..=150.0).contains(&degrees)
        && (1.0..=3.0).contains(&shape)
        && [near2, far2, shape2] == [near, far, shape]
        && (found || ((degrees2 - degrees).abs() < 30.0 && ((degrees2.to_radians() / 2.0).tan() - half_high).abs() < 0.05 && (half_wide - half_high * shape).abs() < 0.05))
}

/// The title's own frame as high as `fov` radians (none: as the title has
/// it), by the number the title makes its projection from: what the title's
/// CPU decides by its camera (what is in view at all) follows, as a change
/// of the matrices on their way to the card does not. The first ask starts
/// a thread that finds the place (`folder` keeps where it was, for the next
/// run) and then holds the number there against the title's own writes.
pub(super) fn hold_fov(fov: Option<(f32, f32)>, folder: &'static std::path::Path) -> bool {
    FOV_ASKED.store(fov.map_or(0, |(f, _)| f.to_degrees().to_bits()), Relaxed);
    NEAR_ASKED.store(fov.map_or(0, |(_, near)| near.to_bits()), Relaxed);
    if fov.is_some() && FOV_AT.compare_exchange(0, 1, Relaxed, Relaxed).is_ok() {
        let _ = std::thread::Builder::new().name("victory-vr-fov".into()).spawn(move || keep_fov(folder));
    }
    FOV_AT.load(Relaxed) > 1
}

fn keep_fov(folder: &'static std::path::Path) {
    let started = std::time::Instant::now();
    // Where it was in an earlier run first (the title lays its memory out
    // much alike from run to run), then the memory around there, then all.
    let hint = std::fs::read_to_string(folder.join("fov_hint.txt")).ok().and_then(|t| usize::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok());
    let mut found: Vec<usize> = hint.into_iter().filter(|&h| is_camera(h, false)).collect();
    // The shape (16:9 as a float) stands right behind the degrees.
    let cameras = |start: usize, end: usize| scan_in(start, end, &[16.0 / 9.0], 64, &|at| is_camera(at - 4, false)).into_iter().map(|(at, _)| at - 4);
    found.extend(cameras(0xd0_0000_0000, 0xe0_0000_0000));
    if found.is_empty() {
        found.extend(cameras(0, 0x7000_0000_0000));
    }
    found.dedup();
    let mut out = Vec::new();
    for &at in &found {
        let floats: Vec<f32> = (-64..192).filter_map(|k| float_at((at as isize + k * 4) as usize)).collect();
        let _ = writeln!(out, "at {at:#x}; floats from -256: {floats:?}");
    }
    let _ = writeln!(out, "{} places hold a camera's numbers, found in {:.0} s", found.len(), started.elapsed().as_secs_f32());
    let _ = std::fs::write(folder.join("fov_place.txt"), out);
    // Several cameras stand in the title's memory (the one played with, a
    // cutscene's, a look-around one...): the one the picture is drawn by is
    // the one whose degrees the projection follows.
    let (_, high) = seen();
    let drawn_by = found.iter().copied().find(|&at| {
        let Some(was) = float_at(at) else {
            return false;
        };
        let from = FRAMES.load(Relaxed);
        let until = std::time::Instant::now() + std::time::Duration::from_millis(1500);
        let mut follows = false;
        while FRAMES.load(Relaxed) < from + 6 && std::time::Instant::now() < until {
            put(at, was * 1.3);
            put(at + 16, was * 1.3);
            std::thread::sleep(std::time::Duration::from_millis(1));
            follows |= FRAMES.load(Relaxed) >= from + 2 && (seen().1 - high).abs() > high * 0.06;
        }
        put(at, was);
        put(at + 16, was);
        std::thread::sleep(std::time::Duration::from_millis(150));
        follows
    });
    let Some(at) = drawn_by else {
        tracing::warn!(places = found.len(), "the headset mode: no camera of the title's is the one the picture follows");
        FOV_AT.store(0, Relaxed);
        std::thread::sleep(std::time::Duration::from_secs(3));
        return;
    };
    let _ = std::fs::write(folder.join("fov_hint.txt"), format!("{at:#x}"));
    FOV_AT.store(at, Relaxed);
    tracing::info!(at = format_args!("{at:#x}"), places = found.len(), "the headset mode: the title's camera numbers are found");
    // The title writes its own degrees there again and again: ours are put
    // back faster than its frames go.
    let mut own: Option<f32> = None;
    let mut own_near: Option<f32> = None;
    loop {
        let asked = f32::from_bits(FOV_ASKED.load(Relaxed));
        let near = f32::from_bits(NEAR_ASKED.load(Relaxed));
        if !is_camera(at, true) {
            // Another camera now (a cutscene's), or the memory has gone.
            std::thread::sleep(std::time::Duration::from_millis(200));
            continue;
        }
        if asked > 0.0 {
            let now = float_at(at).unwrap_or(asked);
            if (now - asked).abs() > 0.01 {
                own = Some(now);
            }
            put(at, asked);
            put(at + 16, asked);
            if near > 0.0 {
                if let Some(now) = float_at(at - 8).filter(|now| (now - near).abs() > 1e-4) {
                    own_near = Some(now);
                }
                put(at - 8, near);
                put(at + 8, near);
            } else if let Some(was) = own_near.take() {
                put(at - 8, was);
                put(at + 8, was);
            }
            std::thread::sleep(std::time::Duration::from_micros(400));
        } else {
            if let Some(was) = own.take() {
                put(at, was);
                put(at + 16, was);
            }
            if let Some(was) = own_near.take() {
                put(at - 8, was);
                put(at + 8, was);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// The hunt for where the title keeps its camera's place (a file
/// `hunt_place` in the probe's folder): every run of three floats that is
/// the main view's camera's place in the world (or its negative) is lifted
/// by three metres for a few frames, and the place the title then gives the
/// card is looked at. Those it follows are written to `hunt_place.txt` with
/// what stands around them: the camera's turn should be beside.
pub(super) fn start_place(folder: &'static std::path::Path) {
    let _ = std::thread::Builder::new().name("victory-vr-hunt".into()).spawn(move || {
        let mut out = Vec::new();
        let Some(place) = main_place() else {
            return;
        };
        let started = std::time::Instant::now();
        // The camera drifts with the boat: a place is the camera's if it
        // is within half a metre of where the camera is now.
        let near_now = |at: usize, sign: f32| -> bool {
            let Some(now) = main_place() else {
                return false;
            };
            (0..3).all(|k| float_at(at + k * 4).is_some_and(|v| (v * sign - now[k]).abs() < 0.5))
        };
        let mut found: Vec<(usize, f32)> = Vec::new();
        for (start, end) in [(0xd0_0000_0000usize, 0xe0_0000_0000usize), (0, 0xd0_0000_0000), (0xe0_0000_0000, 0x7000_0000_0000)] {
            // (Floats are looked for by their bits: positive ones only, so
            // a place whose x is below zero is looked for by its negative.)
            let sign = if place[0] >= 0.0 { 1.0f32 } else { -1.0 };
            let x = place[0] * sign;
            found.extend(scan_ranges(start, end, &[(x - 0.5, x + 0.5)], 4000, &|at| near_now(at, sign)).into_iter().map(|(at, _)| (at, sign)));
            if found.len() >= 40 {
                break;
            }
        }
        found.sort_by_key(|&(at, _)| at);
        found.dedup_by_key(|&mut (at, _)| at);
        let _ = writeln!(out, "the camera's place {place:?}: {} places hold it, found in {:.0} s", found.len(), started.elapsed().as_secs_f32());
        let _ = std::fs::write(folder.join("hunt_place.txt"), &out);
        // Those that are still the camera's place a second later are not
        // the ring of a frame's constants.
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let held: Vec<(usize, f32)> = found.iter().copied().filter(|&(at, sign)| near_now(at, sign)).collect();
        let _ = writeln!(out, "{} of them held", held.len());
        // Four at a time: a trap on the height of each. Who writes it, and
        // how often; then each is lifted by three metres right after every
        // write of the title's, for some frames: does the picture's camera
        // go up with it?
        let mut hits = 0;
        for four in held.chunks(4).take(40) {
            for k in 0..4 {
                super::trap::set(k, four.get(k).map_or(0, |&(at, _)| at + 8), Some(lift));
            }
            let armed = super::trap::arm();
            std::thread::sleep(std::time::Duration::from_millis(400));
            for (k, &(at, sign)) in four.iter().enumerate() {
                let (writes, from) = super::trap::hits(k);
                let Some(before) = main_place() else {
                    continue;
                };
                LIFT[k].store((3.0 * sign).to_bits(), Relaxed);
                let from_frame = FRAMES.load(Relaxed);
                let until = std::time::Instant::now() + std::time::Duration::from_millis(1500);
                let mut follows = false;
                while FRAMES.load(Relaxed) < from_frame + 6 && std::time::Instant::now() < until {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    follows |= main_place().is_some_and(|now| (now[2] - before[2]).abs() > 1.5);
                }
                LIFT[k].store(0, Relaxed);
                let around: Vec<f32> = (-40..24).filter_map(|i| float_at((at as isize + i * 4) as usize)).collect();
                let _ = writeln!(out, "{} {at:#x} (sign {sign}): {writes} writes in 0.4 s from code at {from:#x} ({armed} threads armed); floats from -160: {around:?}", if follows { "FOLLOWED" } else { "held" });
                hits += usize::from(follows);
                let _ = std::fs::write(folder.join("hunt_place.txt"), &out);
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        for k in 0..4 {
            super::trap::set(k, 0, None);
        }
        super::trap::arm();
        let _ = writeln!(out, "{hits} places the camera's place follows, of {}", found.len().min(600));
        let _ = std::fs::write(folder.join("hunt_place.txt"), &out);
        tracing::info!(hits, "the hunt for the camera's place is over: hunt_place.txt");
    });
}

/// How much is added to a trapped float right after each write of the
/// title's (bits of an `f32`; 0 nothing): the hunt's lift.
static LIFT: [AtomicU32; 4] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

fn lift(k: usize, at: usize, registers: &mut super::trap::CONTEXT) {
    spy(k, registers);
    let by = f32::from_bits(LIFT[k].load(Relaxed));
    if by != 0.0 {
        // SAFETY: four bytes the title wrote an instruction ago.
        unsafe {
            let p = at as *mut f32;
            p.write_volatile(p.read_volatile() + by);
        }
    }
}

/// The camera's place where the title's view is put together (a file
/// `hunt_view` in the probe's folder, once the camera's numbers are found):
/// the structure that holds the degrees also holds the camera's place,
/// negated, three times (132, 448 and 704 bytes on: a vector, and the last
/// row of the camera's matrix, twice). A trap on the height of each: who
/// writes it; then it is changed right after each of the title's writes so
/// that the camera stands three metres higher: does the picture follow?
pub(super) fn start_view(folder: &'static std::path::Path, offsets: Vec<usize>) {
    let _ = std::thread::Builder::new().name("victory-vr-hunt".into()).spawn(move || {
        let mut out = Vec::new();
        let at = FOV_AT.load(Relaxed);
        if at <= 1 {
            let _ = std::fs::write(folder.join("hunt_view.txt"), "the camera's numbers are not found yet\n");
            return;
        }
        // The view object begins 0x6f8 bytes before the degrees.
        let places: Vec<usize> = offsets.iter().take(4).map(|o| at - 0x6f8 + o).collect();
        for k in 0..4 {
            super::trap::set(k, places.get(k).copied().unwrap_or(0), Some(lift));
        }
        let armed = super::trap::arm();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let mut tries: Vec<Vec<usize>> = (0..places.len()).map(|k| vec![k]).collect();
        tries.push((0..places.len()).collect());
        for which in tries {
            let before = main_place();
            let counts: Vec<(u64, usize)> = which.iter().map(|&k| super::trap::hits(k)).collect();
            for &k in &which {
                LIFT[k].store((-3.0f32).to_bits(), Relaxed);
            }
            let from_frame = FRAMES.load(Relaxed);
            let until = std::time::Instant::now() + std::time::Duration::from_millis(2500);
            let mut most = 0.0f32;
            while FRAMES.load(Relaxed) < from_frame + 10 && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(5));
                if let (Some(b), Some(now)) = (before, main_place()) {
                    most = most.max((now[2] - b[2]).abs());
                }
            }
            for &k in &which {
                LIFT[k].store(0, Relaxed);
            }
            let _ = writeln!(out, "places {which:?} (of {places:x?}): writes and code before {counts:x?}; the picture's camera moved {most:.2} m ({armed} threads armed)");
            let _ = std::fs::write(folder.join("hunt_view.txt"), &out);
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        for k in 0..4 {
            super::trap::set(k, 0, None);
        }
        super::trap::arm();
        spied(&mut out);
        // What stands at the three places, and around the camera's matrix.
        let around: Vec<f32> = (96..128).filter_map(|i| float_at(at + i * 4)).collect();
        let _ = writeln!(out, "floats from +384: {around:?}");
        let _ = writeln!(out, "done");
        let _ = std::fs::write(folder.join("hunt_view.txt"), &out);
    });
}

/// Who writes the places `places` (up to three; a file `spy` in the probe's
/// folder: addresses in hex, or `view+<hex>` from the main view's object):
/// how many writes in 0.7 s, from where in the code, the registers at the
/// first three, and the floats that stand there. Into `spy.txt`.
pub(super) fn start_spy(folder: &'static std::path::Path, places: Vec<usize>) {
    let _ = std::thread::Builder::new().name("victory-vr-hunt".into()).spawn(move || {
        let mut out = Vec::new();
        for k in 0..3 {
            LIFT[k].store(0, Relaxed);
            SPIES[k].store(0, Relaxed);
            super::trap::set(k, places.get(k).copied().unwrap_or(0), Some(lift));
        }
        let armed = super::trap::arm();
        std::thread::sleep(std::time::Duration::from_millis(700));
        for (k, at) in places.iter().take(3).enumerate() {
            let (writes, from) = super::trap::hits(k);
            let around: Vec<f32> = (0..12).filter_map(|i| float_at((at & !15) + i * 4 - 16)).collect();
            let _ = writeln!(out, "place {k} at {at:#x}: {writes} writes in 0.7 s, the last from {from:#x} ({armed} threads armed); floats from 16 before its row: {around:?}");
        }
        for k in 0..3 {
            super::trap::set(k, 0, None);
        }
        super::trap::arm();
        spied(&mut out);
        let _ = writeln!(out, "done");
        let _ = std::fs::write(folder.join("spy.txt"), &out);
    });
}

/// The registers at the first writes to each trapped place, for reading
/// what copies the camera and from where: three writes a place, eighteen
/// numbers each (where in the code, then rax, rbx, rcx, rdx, rsi, rdi, r8 to
/// r11, the stack's top and six numbers on it).
static SPIED: [AtomicU64; 4 * 3 * 18] = [const { AtomicU64::new(0) }; 4 * 3 * 18];
static SPIES: [AtomicU32; 4] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

fn spy(k: usize, r: &super::trap::CONTEXT) {
    let n = SPIES[k].fetch_add(1, Relaxed) as usize;
    if n >= 3 {
        return;
    }
    let mut numbers = [r.Rip, r.Rax, r.Rbx, r.Rcx, r.Rdx, r.Rsi, r.Rdi, r.R8, r.R9, r.R10, r.R11, r.Rsp, 0, 0, 0, 0, 0, 0];
    for (i, slot) in numbers[12..].iter_mut().enumerate() {
        // SAFETY: the top of the stack of the thread that is stopped here.
        *slot = unsafe { ((r.Rsp as usize + i * 8) as *const u64).read_volatile() };
    }
    for (i, v) in numbers.iter().enumerate() {
        SPIED[(k * 3 + n) * 18 + i].store(*v, Relaxed);
    }
}

/// What [`spy`] kept, written out: each number with the start of the
/// memory it lies in when it is an address of code (so that a place in the
/// title's image can be told from one in a system library).
fn spied(out: &mut Vec<u8>) {
    use windows_sys::Win32::System::Memory::{MEM_IMAGE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let image = |v: u64| -> Option<u64> {
        // SAFETY: a query of our own address space.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let asked = unsafe { VirtualQuery(v as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
        (asked != 0 && info.Type == MEM_IMAGE).then_some(info.AllocationBase as u64)
    };
    let names = ["rip", "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11", "rsp", "s0", "s1", "s2", "s3", "s4", "s5"];
    for k in 0..4 {
        for n in 0..(SPIES[k].load(Relaxed) as usize).min(3) {
            let _ = write!(out, "spied place {k} write {n}:");
            for (i, name) in names.iter().enumerate() {
                let v = SPIED[(k * 3 + n) * 18 + i].load(Relaxed);
                match image(v) {
                    Some(base) => {
                        let _ = write!(out, " {name}={v:#x}(image {base:#x}+{:#x})", v - base);
                    }
                    None => {
                        let _ = write!(out, " {name}={v:#x}");
                    }
                }
            }
            let _ = writeln!(out);
        }
        SPIES[k].store(0, Relaxed);
    }
}

/// Memory written to files, for reading the title's code that the traps
/// named (a file `dump_code` in the probe's folder: triples of hexadecimal
/// numbers, a start, an offset from it and a length; each range goes to
/// `code_<offset>.bin`).
pub(super) fn dump(folder: &std::path::Path, said: &str) {
    let numbers: Vec<usize> = said.split_whitespace().filter_map(|v| usize::from_str_radix(v.trim_start_matches("0x"), 16).ok()).collect();
    for triple in numbers.chunks_exact(3) {
        let (base, offset, len) = (triple[0], triple[1], triple[2].min(1 << 20));
        let mut bytes = vec![0u8; len];
        let got = read(base + offset, &mut bytes);
        let _ = std::fs::write(folder.join(format!("code_{offset:x}.bin")), if got { &bytes[..] } else { &[] });
        tracing::info!(base = format_args!("{base:#x}"), offset = format_args!("{offset:#x}"), len, got, "the hunt: memory is written out");
    }
}

/// The chase up the copies of the camera's place (a file `chase` in the
/// probe's folder, once the camera's numbers are found): from the view
/// object's own (0x118 bytes into it), a trap tells who writes it. A copy
/// of a block (the destination and the source go side by side in two
/// registers, and the float at the source's place is the one written) is
/// followed to its source, up to six times; what is not a copy is the code
/// that makes the camera's place: its registers and the code around it are
/// written to `chase.txt` and `code_<offset>.bin`.
pub(super) fn start_chase(folder: &'static std::path::Path) {
    let _ = std::thread::Builder::new().name("victory-vr-hunt".into()).spawn(move || {
        use windows_sys::Win32::System::Memory::{MEM_IMAGE, MEMORY_BASIC_INFORMATION, VirtualQuery};
        let image = |v: u64| -> Option<u64> {
            // SAFETY: a query of our own address space.
            let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let asked = unsafe { VirtualQuery(v as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
            (asked != 0 && info.Type == MEM_IMAGE).then_some(info.AllocationBase as u64)
        };
        let mut out = Vec::new();
        let at = FOV_AT.load(Relaxed);
        if at <= 1 {
            let _ = std::fs::write(folder.join("chase.txt"), "the camera's numbers are not found yet\n");
            return;
        }
        let mut place = at - 0x6f8 + 0x118;
        for level in 0..6 {
            for k in 0..4 {
                SPIES[k].store(0, Relaxed);
                super::trap::set(k, if k == 0 { place } else { 0 }, Some(lift));
            }
            let armed = super::trap::arm();
            // (A thread not yet gone over may have trapped at the place
            // before: what was kept until now is not this place's.)
            std::thread::sleep(std::time::Duration::from_millis(20));
            let (stale, _) = super::trap::hits(0);
            SPIES[0].store(0, Relaxed);
            let until = std::time::Instant::now() + std::time::Duration::from_millis(2500);
            while SPIES[0].load(Relaxed) < 2 && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let writes = super::trap::hits(0).0 - stale;
            let r: Vec<u64> = (0..18).map(|i| SPIED[i].load(Relaxed)).collect();
            let (rip, rax, rcx, rdx) = (r[0], r[1], r[3], r[4]);
            let _ = writeln!(out, "level {level}: place {place:#x} holds {:?}; {writes} writes ({armed} threads armed); written from {rip:#x} (image {:x?}); rax {rax:#x} rcx {rcx:#x} rdx {rdx:#x}; stack {:x?}; images of the stack {:x?}", float_at(place), image(rip), &r[12..], r[12..].iter().map(|&v| image(v).map(|b| v - b)).collect::<Vec<_>>());
            let _ = std::fs::write(folder.join("chase.txt"), &out);
            if writes == 0 {
                break;
            }
            // A copy: the source's cursor in rdx beside the destination's
            // in rcx, and the same float at the source's place.
            let source = (place as u64).wrapping_sub(rcx).wrapping_add(rdx) as usize;
            let same = source != place && float_at(source).zip(float_at(place)).is_some_and(|(a, b)| (a - b).abs() < 1e-3 && a.abs() > 1e-3);
            if !same {
                // Not a copy we know: the code is kept for reading.
                if let Some(base) = image(rip) {
                    let offset = (rip - base) as usize & !0xfff;
                    dump(folder, &format!("{base:x} {:x} 2000", offset.saturating_sub(0x1000)));
                    let _ = writeln!(out, "the code around it is written out: image {base:#x}, offset {:#x} (rip at {:#x})", offset.saturating_sub(0x1000), rip - base);
                }
                break;
            }
            let around: Vec<f32> = (-6..2).filter_map(|i| float_at((source as isize + i * 4) as usize)).collect();
            let _ = writeln!(out, "  copied from {source:#x}; floats from -24 there: {around:?}");
            place = source;
        }
        for k in 0..4 {
            super::trap::set(k, 0, None);
        }
        super::trap::arm();
        let _ = writeln!(out, "done");
        let _ = std::fs::write(folder.join("chase.txt"), &out);
    });
}

/// The hunt up from the view's camera (a file `hunt_frames` in the probe's
/// folder, with first person on): the title hands its view a camera made
/// from something it keeps. Every place that holds the camera's own place
/// as it is handed in (its three floats side by side) and still does a
/// second later is trapped, three at a time, and lifted by three metres
/// right after each write of the title's: where the camera handed in goes
/// up with it, the place is upstream of the view. Those are written to
/// `hunt_frames.txt` with who writes them and what stands around.
pub(super) fn start_frames(folder: &'static std::path::Path) {
    let _ = std::thread::Builder::new().name("victory-vr-hunt".into()).spawn(move || {
        let mut out = Vec::new();
        let Some((place, _)) = super::own::input() else {
            let _ = std::fs::write(folder.join("hunt_frames.txt"), "the main view's camera is not known yet
");
            return;
        };
        let started = std::time::Instant::now();
        let near_now = |at: usize| -> bool {
            let Some((now, _)) = super::own::input() else {
                return false;
            };
            (0..3).all(|k| float_at(at + k * 4).is_some_and(|v| (v - now[k]).abs() < 0.4))
        };
        let mut found: Vec<usize> = scan_ranges(0, 0x7000_0000_0000, &[(place[0] - 0.4, place[0] + 0.4)], 4000, &near_now).into_iter().map(|(at, _)| at).collect();
        found.sort_unstable();
        found.dedup();
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let held: Vec<usize> = found.iter().copied().filter(|&at| near_now(at)).collect();
        let _ = writeln!(out, "the camera's place as handed in {place:?}: {} places hold it, {} still a second later; found in {:.0} s", found.len(), held.len(), started.elapsed().as_secs_f32());
        let _ = std::fs::write(folder.join("hunt_frames.txt"), &out);
        let mut hits = 0;
        for three in held.chunks(3).take(60) {
            for k in 0..3 {
                SPIES[k].store(0, Relaxed);
                super::trap::set(k, three.get(k).map_or(0, |&at| at + 8), Some(lift));
            }
            super::trap::arm();
            std::thread::sleep(std::time::Duration::from_millis(350));
            for (k, &at) in three.iter().enumerate() {
                let (writes, from) = super::trap::hits(k);
                let Some((before, _)) = super::own::input() else {
                    continue;
                };
                LIFT[k].store(3.0f32.to_bits(), Relaxed);
                let from_frame = FRAMES.load(Relaxed);
                let until = std::time::Instant::now() + std::time::Duration::from_millis(1500);
                let mut most = 0.0f32;
                while FRAMES.load(Relaxed) < from_frame + 6 && std::time::Instant::now() < until {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    if let Some((now, _)) = super::own::input() {
                        most = most.max((now[2] - before[2]).abs());
                    }
                }
                LIFT[k].store(0, Relaxed);
                let follows = most > 1.5;
                let around: Vec<f32> = (-16..8).filter_map(|i| float_at((at as isize + i * 4) as usize)).collect();
                let _ = writeln!(out, "{} {at:#x}: {writes} writes in 0.35 s from {from:#x}; the camera handed in moved {most:.2} m; floats from -64: {around:?}", if follows { "FOLLOWED" } else { "held" });
                hits += usize::from(follows);
                let _ = std::fs::write(folder.join("hunt_frames.txt"), &out);
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
        for k in 0..3 {
            super::trap::set(k, 0, None);
        }
        super::trap::arm();
        spied(&mut out);
        let _ = writeln!(out, "{hits} places upstream of the view's camera, of {}", held.len().min(180));
        let _ = writeln!(out, "done");
        let _ = std::fs::write(folder.join("hunt_frames.txt"), &out);
    });
}
