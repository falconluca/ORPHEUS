//! Host rules captured for the 104319 Junkenstein scene.
//!
//! Python comparison: e1128509 junkenstein_scene.py / script/scene.py.

/// Pinned scene-host policy: ordinary killed Zomnics/Zombardiers have no
/// authored kill-removal listener. Their corpses receive an eight-second grace.
pub(crate) fn common_corpse_due(hero: u64, death_frame: Option<u32>, frame: u32) -> bool {
    matches!(hero, 0x02e0_0000_0000_0175 | 0x02e0_0000_0000_0177)
        && death_frame
            .and_then(|death| frame.checked_sub(death))
            .is_some_and(|elapsed| u64::from(elapsed) * crate::script_runtime::FRAME_MS >= 8000)
}

/// C1CF60's evidenced ordinary two-team branch. Other team layouts remain
/// unavailable; the first team bit and spectator exclusion are independent.
pub(crate) fn ordinary_hostility(source: u64, target: u64) -> Option<bool> {
    let team = |flags: u64| {
        let bits = (flags >> 23) & 31;
        (bits != 0).then(|| bits.trailing_zeros())
    };
    let (left, right) = (team(source)?, team(target)?);
    if left > 1 || right > 1 {
        return None;
    }
    Some(left != right && (source | target) & (1 << 28) == 0)
}
