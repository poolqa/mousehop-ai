//! Keep the local half of a key gesture balanced across pointer ownership changes.
use std::collections::HashSet;

use input_event::scancode::Linux;

pub(crate) const MODIFIER_KEYS: [Linux; 8] = [
    Linux::KeyLeftShift,
    Linux::KeyRightShift,
    Linux::KeyLeftCtrl,
    Linux::KeyRightCtrl,
    Linux::KeyLeftAlt,
    Linux::KeyRightalt,
    Linux::KeyLeftMeta,
    Linux::KeyRightmeta,
];

/// Replace hook-derived modifier state with a fresh OS snapshot. Low-level
/// hooks can be removed by Windows without delivering the final key-up; the
/// next mouse event or watchdog recovery must then repair the peer state.
pub(crate) fn reconcile_modifiers(
    tracked: &mut HashSet<Linux>,
    actual: impl IntoIterator<Item = Linux>,
) -> bool {
    let actual = actual.into_iter().collect::<HashSet<_>>();
    if *tracked == actual {
        return false;
    }
    *tracked = actual;
    true
}

#[derive(Default)]
pub(crate) struct HostKeyRouting {
    local_down: HashSet<u32>,
}
impl HostKeyRouting {
    /// Whether this physical transition must also reach local Windows.
    pub fn pass_to_host(&mut self, key: u32, state: u8, captured: bool) -> bool {
        if state == 0 {
            let started_locally = self.local_down.remove(&key);
            !captured || started_locally
        } else if !captured {
            self.local_down.insert(key);
            true
        } else {
            false
        }
    }

    pub fn reconcile_modifiers(&mut self, actual: &HashSet<Linux>) {
        self.local_down.retain(|key| {
            Linux::try_from(*key)
                .ok()
                .is_none_or(|key| !MODIFIER_KEYS.contains(&key) || actual.contains(&key))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use input_event::scancode::Linux::*;
    #[test]
    fn modifiers_pressed_before_crossing_are_released_on_both_machines() {
        for key in [
            KeyLeftShift,
            KeyRightShift,
            KeyLeftCtrl,
            KeyRightCtrl,
            KeyLeftAlt,
            KeyRightalt,
            KeyLeftMeta,
            KeyRightmeta,
        ] {
            let mut route = HostKeyRouting::default();
            assert!(route.pass_to_host(key as u32, 1, false));
            assert!(!route.pass_to_host(key as u32, 1, true));
            assert!(route.pass_to_host(key as u32, 0, true));
            // A later remote-only press must not inherit the old local pairing.
            assert!(!route.pass_to_host(key as u32, 1, true));
            assert!(!route.pass_to_host(key as u32, 0, true));
        }
    }
    #[test]
    fn remote_shortcuts_do_not_leak_into_local_apps() {
        let mut route = HostKeyRouting::default();
        for key in [KeyLeftCtrl, KeyA] {
            assert!(!route.pass_to_host(key as u32, 1, true));
            assert!(!route.pass_to_host(key as u32, 0, true));
        }
        assert!(route.pass_to_host(KeyLeftCtrl as u32, 0, false));
    }

    #[test]
    fn physical_snapshot_repairs_a_missed_shift_release() {
        let mut tracked = HashSet::from([KeyLeftShift, KeyRightCtrl]);
        assert!(reconcile_modifiers(&mut tracked, [KeyRightCtrl]));
        assert_eq!(tracked, HashSet::from([KeyRightCtrl]));
        assert!(!reconcile_modifiers(&mut tracked, [KeyRightCtrl]));
    }

    #[test]
    fn repaired_physical_state_clears_stale_local_routing() {
        let mut route = HostKeyRouting::default();
        assert!(route.pass_to_host(KeyLeftShift as u32, 1, false));
        route.reconcile_modifiers(&HashSet::new());
        assert!(!route.pass_to_host(KeyLeftShift as u32, 0, true));
    }
}
