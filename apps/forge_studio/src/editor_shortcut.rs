//! Keyboard mapping independent of the DOM; never executes a document mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditorShortcut {
    Apply,
    Save,
    Undo,
    Redo,
    Navigate(u8),
    ReturnToMap,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Modifiers {
    pub control: bool,
    pub shift: bool,
    pub other: bool,
}

/// Text keeps its own undo/apply keys; saving the project is always explicit.
pub(super) fn allowed_in_text(shortcut: EditorShortcut) -> bool {
    shortcut == EditorShortcut::Save
}

/// Modules and follow-up remain available before opening a map.
pub(super) const fn tab_available(index: usize, zone_open: bool) -> bool {
    crate::atelier_protocol::topic_available(index, zone_open)
}

/// Physical digit keys keep the displayed shortcuts usable on AZERTY keyboards.
pub(super) fn resolve_navigation(code: &str, modifiers: Modifiers) -> Option<EditorShortcut> {
    if !modifiers.control || !modifiers.shift || modifiers.other {
        return None;
    }
    match code {
        "Digit0" => Some(EditorShortcut::ReturnToMap),
        "Digit1" => Some(EditorShortcut::Navigate(0)),
        "Digit2" => Some(EditorShortcut::Navigate(1)),
        "Digit3" => Some(EditorShortcut::Navigate(2)),
        "Digit4" => Some(EditorShortcut::Navigate(3)),
        "Digit5" => Some(EditorShortcut::Navigate(4)),
        "Digit6" => Some(EditorShortcut::Navigate(5)),
        "Digit7" => Some(EditorShortcut::Navigate(6)),
        "Digit8" => Some(EditorShortcut::Navigate(7)),
        _ => None,
    }
}

pub(super) fn resolve(key: &str, modifiers: Modifiers) -> Option<EditorShortcut> {
    if !modifiers.control || modifiers.other {
        return None;
    }
    match (key.to_ascii_lowercase().as_str(), modifiers.shift) {
        ("enter", false) => Some(EditorShortcut::Apply),
        ("s", false) => Some(EditorShortcut::Save),
        ("z", false) => Some(EditorShortcut::Undo),
        ("y", false) | ("z", true) => Some(EditorShortcut::Redo),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_profiles_require_a_map_only_for_map_tools() {
        for index in 0..8 {
            assert!(tab_available(index, true));
            assert_eq!(tab_available(index, false), matches!(index, 0 | 7));
        }
        assert!(!tab_available(8, true));
    }
    #[test]
    fn navigation_requires_the_full_chord_and_keeps_text_local() {
        let chord = Modifiers {
            control: true,
            shift: true,
            other: false,
        };
        assert_eq!(
            resolve_navigation("Digit0", chord),
            Some(EditorShortcut::ReturnToMap)
        );
        for index in 0..8 {
            let shortcut = resolve_navigation(&format!("Digit{}", index + 1), chord).unwrap();
            assert_eq!(shortcut, EditorShortcut::Navigate(index));
            assert!(!allowed_in_text(shortcut));
        }
        assert_eq!(resolve_navigation("Digit9", chord), None);
        assert_eq!(
            resolve_navigation(
                "Digit1",
                Modifiers {
                    other: true,
                    ..chord
                }
            ),
            None
        );
        assert_eq!(
            resolve_navigation(
                "Digit1",
                Modifiers {
                    shift: false,
                    ..chord
                }
            ),
            None
        );
        assert_eq!(
            resolve_navigation(
                "Digit1",
                Modifiers {
                    control: false,
                    ..chord
                }
            ),
            None
        );
        assert!(!allowed_in_text(EditorShortcut::ReturnToMap));
    }
    #[test]
    fn text_fields_keep_editing_history_but_allow_project_save() {
        assert!(allowed_in_text(EditorShortcut::Save));
        for shortcut in [
            EditorShortcut::Apply,
            EditorShortcut::Undo,
            EditorShortcut::Redo,
        ] {
            assert!(!allowed_in_text(shortcut));
        }
    }
    #[test]
    fn editor_shortcuts_are_explicit_and_do_not_capture_other_chords() {
        let ctrl = Modifiers {
            control: true,
            ..Modifiers::default()
        };
        assert_eq!(resolve("s", ctrl), Some(EditorShortcut::Save));
        assert_eq!(resolve("Enter", ctrl), Some(EditorShortcut::Apply));
        assert_eq!(
            resolve(
                "Enter",
                Modifiers {
                    shift: true,
                    ..ctrl
                }
            ),
            None
        );
        assert_eq!(resolve("Z", ctrl), Some(EditorShortcut::Undo));
        assert_eq!(resolve("y", ctrl), Some(EditorShortcut::Redo));
        assert_eq!(
            resolve(
                "z",
                Modifiers {
                    shift: true,
                    ..ctrl
                }
            ),
            Some(EditorShortcut::Redo)
        );
        for key in ["s", "z", "y", "Enter", "Escape", "a"] {
            assert_eq!(resolve(key, Modifiers::default()), None);
            assert_eq!(
                resolve(
                    key,
                    Modifiers {
                        other: true,
                        ..ctrl
                    }
                ),
                None
            );
        }
        assert_eq!(
            resolve(
                "s",
                Modifiers {
                    shift: true,
                    ..ctrl
                }
            ),
            None
        );
        assert_eq!(
            resolve(
                "y",
                Modifiers {
                    shift: true,
                    ..ctrl
                }
            ),
            None
        );
    }
}
