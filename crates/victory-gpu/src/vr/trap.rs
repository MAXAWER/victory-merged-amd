//! (Local) Traps on the title's writes: the processor's four data
//! breakpoints, set on every thread of the process.
//!
//! The title works its camera out and hands it on at once: a value of ours
//! put over the title's from another thread comes too late or is put over
//! again. A data breakpoint gives us the thread that wrote, right after its
//! write and before its next instruction: what is put there then is what
//! everything after reads.
//!
//! Up to four places of four bytes ([`set`]). On a write to one, the handler
//! counts it, keeps where in the code it was written from, and calls what
//! was given for the place ([`Then`]). Threads take the breakpoints when
//! [`arm`] goes over them: again every little while, for threads made since.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::CloseHandle;
pub(super) use windows_sys::Win32::System::Diagnostics::Debug::CONTEXT;
use windows_sys::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, EXCEPTION_POINTERS, GetThreadContext, SetThreadContext};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT, THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME};

/// What is done right after a write to a trapped place, on the thread that
/// wrote: the place's number, its address, and the thread's registers as
/// they were right after the write (they may be changed).
pub(super) type Then = fn(usize, usize, &mut CONTEXT);

static PLACES: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
/// Whether a place is an instruction about to run (not four bytes written).
static RUNS: [std::sync::atomic::AtomicBool; 4] = [const { std::sync::atomic::AtomicBool::new(false) }; 4];
static THENS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static HITS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static FROM: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];

/// `EXCEPTION_SINGLE_STEP`: what a data breakpoint raises.
const SINGLE_STEP: i32 = 0x8000_0004u32 as i32;
/// `CONTEXT_AMD64 | CONTEXT_DEBUG_REGISTERS`.
const DEBUG_REGISTERS: u32 = 0x0010_0010;

thread_local! {
    /// This thread is in the handler: a write of ours to a trapped place
    /// traps too, and is let through.
    static INSIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

unsafe extern "system" fn on_step(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: the system's own records of the exception, ours to read and
    // (the context) to change while handling it.
    let (record, context) = unsafe { (&*(*info).ExceptionRecord, &mut *(*info).ContextRecord) };
    if record.ExceptionCode != SINGLE_STEP || context.Dr6 & 0xF == 0 {
        return 0; // not ours: the next handler
    }
    let hit = context.Dr6 & 0xF;
    context.Dr6 = 0;
    if INSIDE.with(|i| i.replace(true)) {
        return -1; // a write of ours: go on
    }
    for k in 0..4 {
        if hit & (1 << k) != 0 {
            HITS[k].fetch_add(1, Relaxed);
            FROM[k].store(context.Rip as usize, Relaxed);
            let (at, then) = (PLACES[k].load(Relaxed), THENS[k].load(Relaxed));
            if at != 0 && then != 0 {
                // SAFETY: a `Then` stored by `set`.
                let then: Then = unsafe { std::mem::transmute::<usize, Then>(then) };
                then(k, at, context);
            }
        }
    }
    INSIDE.with(|i| i.set(false));
    if (0..4).any(|k| hit & (1 << k) != 0 && RUNS[k].load(Relaxed)) {
        // The instruction itself has not run yet: it does now, once,
        // without stopping here again (the resume flag).
        context.EFlags |= 0x1_0000;
    }
    -1 // go on where the thread was
}

/// Eight bytes of the title's code at `at` (eight-aligned) made `new` where
/// they are `old`, in one store (a thread running there sees the old eight or
/// the new, never a mix: the instructions' bounds must stay where they were);
/// whether they are `new` now.
pub(super) fn swap_code(at: usize, old: [u8; 8], new: [u8; 8]) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at == 0 || !at.is_multiple_of(8) {
        return false;
    }
    let (old, new) = (u64::from_le_bytes(old), u64::from_le_bytes(new));
    // SAFETY: eight aligned bytes of the title's image, which stays mapped.
    let cell = unsafe { &*(at as *const AtomicU64) };
    match cell.load(SeqCst) {
        now if now == new => return true,
        now if now != old => return false,
        _ => {}
    }
    let mut was = 0u32;
    // SAFETY: the protection of a page of the title's code, put back below.
    if unsafe { VirtualProtect(at as *const _, 8, PAGE_EXECUTE_READWRITE, &mut was) } == 0 {
        return false;
    }
    let done = cell.compare_exchange(old, new, SeqCst, SeqCst).is_ok();
    // SAFETY: as above; the cache flush of our own process's code.
    unsafe {
        let mut ours = 0u32;
        VirtualProtect(at as *const _, 8, was, &mut ours);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, 8);
    }
    done
}

/// Place `k` (0 to 3) is the four bytes at `at` (0: none), with `then` done
/// after each write to it. Threads take it at the next [`arm`].
pub(super) fn set(k: usize, at: usize, then: Option<Then>) {
    static HANDLER: std::sync::Once = std::sync::Once::new();
    // SAFETY: a handler that lives as long as the process, first in line.
    HANDLER.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(on_step));
    });
    THENS[k].store(then.map_or(0, |t| t as usize), Relaxed);
    RUNS[k].store(false, Relaxed);
    PLACES[k].store(at & !3, Relaxed);
    HITS[k].store(0, Relaxed);
    FROM[k].store(0, Relaxed);
}

/// Place `k` is the instruction at `at`: `then` is done each time a thread
/// is about to run it (the registers are the instruction's own, and may be
/// changed), and the instruction then runs. Threads take it at the next
/// [`arm`].
pub(super) fn set_run(k: usize, at: usize, then: Option<Then>) {
    set(k, 0, then);
    RUNS[k].store(true, Relaxed);
    PLACES[k].store(at, Relaxed);
}

/// How many writes place `k` has had since it was set, and where in the
/// code the last one was made.
pub(super) fn hits(k: usize) -> (u64, usize) {
    (HITS[k].load(Relaxed), FROM[k].load(Relaxed))
}

/// Every thread of the process but this one takes the places as they are
/// now. How many did.
pub(super) fn arm() -> usize {
    let places: [usize; 4] = std::array::from_fn(|k| PLACES[k].load(Relaxed));
    // For each place set: on (bit 2k), on writes (01 at 16 + 4k), four
    // bytes wide (11 at 18 + 4k).
    let mut control = 0u64;
    for (k, &at) in places.iter().enumerate() {
        if at != 0 && RUNS[k].load(Relaxed) {
            // On, when run, one byte.
            control |= 1 << (2 * k);
        } else if at != 0 {
            control |= 1 << (2 * k) | 0b01 << (16 + 4 * k) | 0b11 << (18 + 4 * k);
        }
    }
    let mut armed = 0;
    // How far it got, for when no thread takes them: threads of ours seen,
    // opened, held, read, and the system's last error.
    let mut got = [0usize; 4];
    let mut error = 0;
    // SAFETY: a list of the system's threads, read with its own calls;
    // each of ours is held still only while its debug registers are set
    // (nothing is asked of the process meanwhile).
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if list.is_null() || list as isize == -1 {
            return 0;
        }
        let (process, this) = (GetCurrentProcessId(), GetCurrentThreadId());
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(list, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == process && entry.th32ThreadID != this {
                got[0] += 1;
                let thread = OpenThread(THREAD_GET_CONTEXT | THREAD_SET_CONTEXT | THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if thread.is_null() {
                    error = windows_sys::Win32::Foundation::GetLastError();
                }
                if !thread.is_null() {
                    got[1] += 1;
                    if SuspendThread(thread) != u32::MAX {
                        got[2] += 1;
                        let mut context: CONTEXT = std::mem::zeroed();
                        context.ContextFlags = DEBUG_REGISTERS;
                        if GetThreadContext(thread, &mut context) == 0 {
                            error = windows_sys::Win32::Foundation::GetLastError();
                        } else {
                            got[3] += 1;
                            context.ContextFlags = DEBUG_REGISTERS;
                            context.Dr0 = places[0] as u64;
                            context.Dr1 = places[1] as u64;
                            context.Dr2 = places[2] as u64;
                            context.Dr3 = places[3] as u64;
                            context.Dr6 = 0;
                            context.Dr7 = control;
                            if SetThreadContext(thread, &context) != 0 {
                                armed += 1;
                            } else {
                                error = windows_sys::Win32::Foundation::GetLastError();
                            }
                        }
                        ResumeThread(thread);
                    }
                    CloseHandle(thread);
                }
            }
            more = Thread32Next(list, &mut entry) != 0;
        }
        CloseHandle(list);
    }
    #[cfg(test)]
    if armed == 0 {
        eprintln!("no thread took the breakpoints: seen {} opened {} held {} read {} error {error}", got[0], got[1], got[2], got[3]);
    }
    if armed == 0 {
        tracing::warn!(seen = got[0], opened = got[1], held = got[2], read = got[3], error, "the traps: no thread took the breakpoints");
    }
    armed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    static CELL: AtomicU32 = AtomicU32::new(0);

    fn put_ours(_k: usize, at: usize, _registers: &mut CONTEXT) {
        // SAFETY: the test's own cell.
        unsafe { (at as *mut u32).write_volatile(77) };
    }

    #[test]
    fn a_write_to_a_trapped_place_is_seen_and_put_over() {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (say, hear) = std::sync::mpsc::channel::<u32>();
        let writer = std::thread::spawn(move || {
            wait.recv().unwrap();
            CELL.store(5, Relaxed);
            // What everything after the write reads: ours.
            say.send(CELL.load(Relaxed)).unwrap();
        });
        set(0, std::ptr::from_ref(&CELL) as usize, Some(put_ours));
        let armed = arm();
        assert!(armed >= 1, "no thread took the breakpoints");
        go.send(()).unwrap();
        assert_eq!(hear.recv().unwrap(), 77);
        writer.join().unwrap();
        let (writes, from) = hits(0);
        assert!(writes >= 1 && from != 0, "{writes} {from:#x}");
        set(0, 0, None);
        arm();
    }
}
