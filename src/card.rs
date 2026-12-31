//! How much of the graphics card's memory this program may still use.
#[cfg(not(test))]
pub(crate) fn left() -> Option<u64> {
    unsafe extern "C" {
        fn shell_left() -> u64;
    }
    // SAFETY: our own library; a question.
    match unsafe { shell_left() } {
        u64::MAX => None,
        left => Some(left),
    }
}
#[cfg(test)]
pub(crate) fn left() -> Option<u64> {
    None
}
