//! Puts functions of ours before the game's, with MinHook. A launcher or another mod may have been there first: then theirs is what comes after ours.
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};

use windows_sys::Win32::System::Memory::*;

#[allow(non_snake_case)]
unsafe extern "C" {
    fn MH_Initialize() -> i32;
    fn MH_CreateHook(target: *mut c_void, detour: *mut c_void, original: *mut *mut c_void) -> i32;
    fn MH_EnableHook(target: *mut c_void) -> i32;
    fn MH_DisableHook(target: *mut c_void) -> i32;
}
const ALREADY: i32 = 1;

/// Those MinHook cannot read (it does not know the instructions with a VEX prefix): (where, the eight bytes that were there, those that go in).
static OWN: Mutex<Vec<(usize, u64, u64)>> = Mutex::new(Vec::new());

/// Some memory a near jump from `at` reaches.
fn near(at: usize) -> Option<usize> {
    const STEP: usize = 0x1_0000;
    (1..0x7000usize).flat_map(|n| [at.checked_sub(n * STEP), at.checked_add(n * STEP)]).flatten().find_map(|a| {
        // SAFETY: asks for fresh memory at a place; none if it is taken.
        let got = unsafe { VirtualAlloc((a & !(STEP - 1)) as *const c_void, 64, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
        (got != 0).then_some(got)
    })
}

/// A function that lies at a multiple of eight and begins with one instruction of eight bytes that means the same anywhere: a jump goes over it in one
/// write, so nobody ever finds half of it.
unsafe fn over_eight(at: usize, ours: usize) -> Result<usize, String> {
    if !at.is_multiple_of(8) {
        return Err("it does not lie at a multiple of eight".into());
    }
    let room = near(at).ok_or("no memory near it")?;
    let far = |to: usize| [&[0xFF, 0x25, 0, 0, 0, 0][..], &to.to_le_bytes()].concat();
    // SAFETY: the room is ours and long enough; the eight bytes are the function's.
    unsafe {
        let was = (at as *const u64).read();
        let code = [&far(ours)[..], &[0xCC; 2], &was.to_le_bytes(), &far(at + 8)].concat();
        std::ptr::copy_nonoverlapping(code.as_ptr(), room as *mut u8, code.len());
        let by = i32::try_from(room as i64 - (at as i64 + 5)).map_err(|_| "too far")?.to_le_bytes();
        let jump = u64::from_le_bytes([0xE9, by[0], by[1], by[2], by[3], 0x90, 0x90, 0x90]);
        OWN.lock().unwrap_or_else(|e| e.into_inner()).push((at, was, jump));
    }
    Ok(room + 16)
}

fn own_ones(on: bool) -> Result<(), String> {
    for &(at, was, jump) in OWN.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        let (from, to) = if on { (was, jump) } else { (jump, was) };
        let mut old = 0;
        // SAFETY: the function's first eight bytes, at a multiple of eight.
        unsafe {
            if VirtualProtect(at as *const c_void, 8, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
                return Err(format!("{at:#x} cannot be written"));
            }
            // (If somebody else changed it meanwhile, theirs stays.)
            let done = AtomicU64::from_ptr(at as *mut u64).compare_exchange(from, to, AcqRel, Acquire);
            VirtualProtect(at as *const c_void, 8, old, &mut old);
            if done.is_err() && on {
                return Err(format!("somebody changed {at:#x} meanwhile"));
            }
        }
    }
    Ok(())
}

pub(crate) fn hex(of: &str) -> Vec<u8> {
    (0..of.len() / 2).map(|i| u8::from_str_radix(&of[2 * i..][..2], 16).unwrap_or(0)).collect()
}

/// It begins as the game's does, or with somebody's jump.
fn is_known(there: &[u8], entry: &[u8]) -> bool {
    there == entry || there[0] == 0xE9 || there[..2] == [0xFF, 0x25]
}

/// Not in effect before [`all_in`].
///
/// # Safety
/// `at` is a function in a program that stays mapped, and `ours` has its signature.
pub(crate) unsafe fn before(at: usize, entry: &[u8], ours: usize, original: &AtomicUsize, what: &str) -> Result<(), String> {
    // SAFETY: by contract.
    let there = unsafe { std::slice::from_raw_parts(at as *const u8, entry.len()) };
    if !is_known(there, entry) {
        return Err(format!("{what}: other code than in the game this is for ({there:02x?})"));
    }
    if there == entry && entry[..4] == [0xC5, 0xFA, 0x10, 0x81] {
        // (`vmovss xmm0, [rcx + n]`: eight bytes.)
        // SAFETY: by contract.
        let was = unsafe { over_eight(at, ours) }.map_err(|e| format!("{what}: {e}"))?;
        original.store(was, Release);
        return Ok(());
    }
    let mut was = std::ptr::null_mut();
    // SAFETY: by contract.
    let done = unsafe {
        match MH_Initialize() {
            0 | ALREADY => MH_CreateHook(at as *mut c_void, ours as *mut c_void, &mut was),
            e => e,
        }
    };
    if done != 0 {
        return Err(format!("{what}: no hook ({done})"));
    }
    original.store(was as usize, Release);
    Ok(())
}

pub(crate) fn all_in() -> Result<(), String> {
    // SAFETY: those that were made above (null: all of them).
    match unsafe { MH_EnableHook(std::ptr::null_mut()) } {
        0 => own_ones(true),
        e => Err(format!("the hooks did not go in ({e})")),
    }
}

pub(crate) fn all_out() {
    // SAFETY: as above. What we made stays in memory: somebody may still be inside.
    unsafe { MH_DisableHook(std::ptr::null_mut()) };
    let _ = own_ones(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    extern "system" fn theirs(a: usize) -> usize {
        std::hint::black_box(a) * 3 + std::hint::black_box(1)
    }
    static WAS: AtomicUsize = AtomicUsize::new(0);
    extern "system" fn ours(a: usize) -> usize {
        // SAFETY: what was there before.
        let was: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(WAS.load(Acquire)) };
        was(a) + 100
    }

    #[test]
    fn a_hook_goes_in_and_out_again() {
        let f: extern "system" fn(usize) -> usize = std::hint::black_box(theirs);
        let at = f as *const () as usize;
        // SAFETY: a function of this test's.
        let entry = unsafe { std::slice::from_raw_parts(at as *const u8, 8) }.to_vec();
        assert!(unsafe { before(at, &[0xCC; 8], 0, &WAS, "wrong") }.is_err());
        unsafe { before(at, &entry, ours as *const () as usize, &WAS, "right") }.unwrap();
        assert_eq!(f(2), 7);
        all_in().unwrap();
        assert_eq!(f(2), 107);
        all_out();
        assert_eq!(f(2), 7);
    }

    #[test]
    fn one_that_minhook_cannot_read_goes_in_and_out_again() {
        // vmovss xmm0, [rcx + 0x90]; vmulss xmm0, xmm0, xmm0; ret
        let code = [0xC5, 0xFA, 0x10, 0x81, 0x90, 0, 0, 0, 0xC5, 0xFA, 0x59, 0xC0, 0xC3];
        static WAS: AtomicUsize = AtomicUsize::new(0);
        extern "system" fn ours(a: usize) -> f32 {
            // SAFETY: what was there before.
            let was: extern "system" fn(usize) -> f32 = unsafe { std::mem::transmute(WAS.load(Acquire)) };
            was(a) + 100.0
        }
        let mut of = [0f32; 64];
        of[36] = 3.0;
        // SAFETY: memory of this test's with a whole function in it.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 64, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize;
            std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len());
            let f: extern "system" fn(usize) -> f32 = std::mem::transmute(at);
            before(at, &code[..8], ours as *const () as usize, &WAS, "eight").unwrap();
            assert_eq!(f(of.as_ptr() as usize), 9.0);
            own_ones(true).unwrap();
            assert_eq!(f(of.as_ptr() as usize), 109.0);
            own_ones(false).unwrap();
            assert_eq!(f(of.as_ptr() as usize), 9.0);
        }
    }

    #[test]
    fn avx_right_after_what_is_moved_does_not_matter() {
        // push rsi; push rdi; sub rsp, 0xf8; vmovaps [rsp + 0xe0], xmm7; lea rax, [rcx + rcx * 2]; vmovaps xmm7, [rsp + 0xe0]; add rsp, 0xf8; pop; pop; ret
        let code = hex("56574881ecf8000000c5f829bc24e0000000488d0449c5f828bc24e00000004881c4f80000005f5ec3");
        static WAS: AtomicUsize = AtomicUsize::new(0);
        extern "system" fn ours(a: usize) -> usize {
            // SAFETY: what was there before.
            let was: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(WAS.load(Acquire)) };
            was(a) + 100
        }
        // SAFETY: memory of this test's with a whole function in it.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 64, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize;
            std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len());
            let f: extern "system" fn(usize) -> usize = std::mem::transmute(at);
            before(at, &code[..16], ours as *const () as usize, &WAS, "avx").unwrap();
            assert_eq!(MH_EnableHook(at as *mut c_void), 0);
            assert_eq!(f(2), 106);
            assert_eq!(MH_DisableHook(at as *mut c_void), 0);
            assert_eq!(f(2), 6);
        }
    }

    #[test]
    fn a_launcher_that_was_there_first_comes_after_us() {
        extern "system" fn launchers(a: usize) -> usize {
            std::hint::black_box(a) + 1000
        }
        static WAS: AtomicUsize = AtomicUsize::new(0);
        extern "system" fn ours(a: usize) -> usize {
            // SAFETY: what was there before.
            let was: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(WAS.load(Acquire)) };
            was(a) + 100
        }
        // SAFETY: memory of this test's: a function whose first bytes became the launcher's jump, by way of a far one near it.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 128, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize;
            let far = [&[0xFFu8, 0x25, 0, 0, 0, 0][..], &(launchers as *const () as usize).to_le_bytes()].concat();
            std::ptr::copy_nonoverlapping([0xE9u8, 59, 0, 0, 0, 0x90, 0x90, 0x90].as_ptr(), at as *mut u8, 8);
            std::ptr::copy_nonoverlapping(far.as_ptr(), (at + 64) as *mut u8, far.len());
            let f: extern "system" fn(usize) -> usize = std::mem::transmute(at);
            assert_eq!(f(2), 1002);
            before(at, &hex("c5fa108190000000c5fa100d88da7d05"), ours as *const () as usize, &WAS, "theirs").unwrap();
            assert_eq!(MH_EnableHook(at as *mut c_void), 0);
            assert_eq!(f(2), 1102);
            assert_eq!(MH_DisableHook(at as *mut c_void), 0);
            assert_eq!(f(2), 1002);
        }
    }
}
