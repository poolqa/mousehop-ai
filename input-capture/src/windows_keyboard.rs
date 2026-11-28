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

#[derive(Default)]
pub(crate) struct HostKeyRouting {
    local_down: HashSet<u32>,
    captured_modifiers: HashSet<Linux>,
}
impl HostKeyRouting {
    /// Whether this physical transition must also reach local Windows.
    pub fn pass_to_host(&mut self, key: u32, state: u8, captured: bool) -> bool {
        let pass = if state == 0 {
            let started_locally = self.local_down.remove(&key);
            !captured || started_locally
        } else if !captured {
            self.local_down.insert(key);
            true
        } else {
            false
        };
        if let Some(modifier) = Linux::try_from(key)
            .ok()
            .filter(|key| MODIFIER_KEYS.contains(key))
        {
            if state == 0 || pass {
                self.captured_modifiers.remove(&modifier);
            } else if !self.local_down.contains(&key) {
                self.captured_modifiers.insert(modifier);
            }
        }
        pass
    }

    pub fn clear_captured_modifiers(&mut self) {
        self.captured_modifiers.clear();
    }

    pub fn reconcile_modifiers(
        &mut self,
        tracked: &mut HashSet<Linux>,
        mut actual: HashSet<Linux>,
    ) -> bool {
        self.local_down.retain(|key| {
            Linux::try_from(*key)
                .ok()
                .is_none_or(|key| !MODIFIER_KEYS.contains(&key) || actual.contains(&key))
        });
        // A key-down swallowed by the hook may be absent from GetAsyncKeyState.
        // Use the hook's transitions for those keys, including across a handoff.
        actual.extend(self.captured_modifiers.iter().copied());
        if *tracked == actual {
            return false;
        }
        *tracked = actual;
        true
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
        let mut route = HostKeyRouting::default();
        let mut tracked = HashSet::from([KeyLeftShift, KeyRightCtrl]);
        assert!(route.reconcile_modifiers(&mut tracked, HashSet::from([KeyRightCtrl])));
        assert_eq!(tracked, HashSet::from([KeyRightCtrl]));
        assert!(!route.reconcile_modifiers(&mut tracked, HashSet::from([KeyRightCtrl])));
    }

    #[test]
    fn repaired_physical_state_clears_stale_local_routing() {
        let mut route = HostKeyRouting::default();
        assert!(route.pass_to_host(KeyLeftShift as u32, 1, false));
        assert!(!route.pass_to_host(KeyLeftShift as u32, 1, true));
        let mut tracked = HashSet::from([KeyLeftShift]);
        assert!(route.reconcile_modifiers(&mut tracked, HashSet::new()));
        assert!(tracked.is_empty());
        assert!(!route.pass_to_host(KeyLeftShift as u32, 0, true));
    }

    #[test]
    fn polling_does_not_drop_a_modifier_swallowed_by_the_hook() {
        for key in MODIFIER_KEYS {
            let mut route = HostKeyRouting::default();
            assert!(!route.pass_to_host(key as u32, 1, true));
            let mut tracked = HashSet::from([key]);
            assert!(!route.reconcile_modifiers(&mut tracked, HashSet::new()));
            assert_eq!(tracked, HashSet::from([key]));

            assert!(!route.pass_to_host(key as u32, 0, true));
            tracked.remove(&key);
            assert!(!route.reconcile_modifiers(&mut tracked, HashSet::new()));
            assert!(tracked.is_empty());
        }
    }

    #[test]
    fn session_lock_discards_captured_modifier_state() {
        let mut route = HostKeyRouting::default();
        assert!(!route.pass_to_host(KeyRightalt as u32, 1, true));
        route.clear_captured_modifiers();
        let mut tracked = HashSet::new();
        assert!(!route.reconcile_modifiers(&mut tracked, HashSet::new()));
        assert!(tracked.is_empty());
    }
}
