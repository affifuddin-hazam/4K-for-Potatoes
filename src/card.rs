//! How much of the graphics card's memory this program may still use.
#[cfg(not(test))]
pub(crate) fn left() -> Option<u64> {
    unsafe extern "C" {
        fn shell_memory(used: *mut u64, may: *mut u64) -> bool;
    }
    let (mut used, mut may) = (0, 0);
    // SAFETY: our own library; a question, and room for both answers.
    if !unsafe { shell_memory(&mut used, &mut may) } {
        tracing::info!("graphics card: how much of its memory is used is not known");
        return None;
    }
    tracing::info!("graphics card: the game uses {} MB, Windows lets it have {} MB", used >> 20, may >> 20);
    Some(may.saturating_sub(used))
}
#[cfg(test)]
pub(crate) fn left() -> Option<u64> {
    None
}
