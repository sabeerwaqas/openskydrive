//! Key → macOS virtual keycode mapping for the US ANSI layout.
//!
//! Only shortcuts go through this table; free text is typed as Unicode and does not depend on
//! the keyboard layout.

use osd_command::{Key, Modifiers, NamedKey};

/// A virtual keycode plus whether Shift is needed to produce the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyStroke {
    pub keycode: u16,
    pub needs_shift: bool,
}

/// Keycodes of the modifier keys themselves, used when a modifier is held on its own.
#[cfg(target_os = "macos")]
pub(crate) const COMMAND: u16 = 0x37;
#[cfg(target_os = "linux")]
pub(crate) const COMMAND: u16 = 125;
#[cfg(target_os = "macos")]
pub(crate) const SHIFT: u16 = 0x38;
#[cfg(target_os = "linux")]
pub(crate) const SHIFT: u16 = 42;
#[cfg(target_os = "macos")]
pub(crate) const OPTION: u16 = 0x3A;
#[cfg(target_os = "linux")]
pub(crate) const OPTION: u16 = 56;
#[cfg(target_os = "macos")]
pub(crate) const CONTROL: u16 = 0x3B;
#[cfg(target_os = "linux")]
pub(crate) const CONTROL: u16 = 29;
#[cfg(target_os = "macos")]
pub(crate) const FUNCTION: u16 = 0x3F;
#[cfg(target_os = "linux")]
pub(crate) const FUNCTION: u16 = 464;

#[cfg(target_os = "macos")]
pub(crate) const RETURN: u16 = 0x24;
#[cfg(target_os = "linux")]
pub(crate) const RETURN: u16 = 28;
#[cfg(target_os = "macos")]
pub(crate) const TAB: u16 = 0x30;
#[cfg(target_os = "linux")]
pub(crate) const TAB: u16 = 15;

/// Unshifted characters on the US ANSI layout and their keycodes.
const PLAIN: &[(char, u16)] = &[
    #[cfg(target_os = "macos")]
    ('a', 0x00),
    #[cfg(target_os = "macos")]
    ('s', 0x01),
    #[cfg(target_os = "macos")]
    ('d', 0x02),
    #[cfg(target_os = "macos")]
    ('f', 0x03),
    #[cfg(target_os = "macos")]
    ('h', 0x04),
    #[cfg(target_os = "macos")]
    ('g', 0x05),
    #[cfg(target_os = "macos")]
    ('z', 0x06),
    #[cfg(target_os = "macos")]
    ('x', 0x07),
    #[cfg(target_os = "macos")]
    ('c', 0x08),
    #[cfg(target_os = "macos")]
    ('v', 0x09),
    #[cfg(target_os = "macos")]
    ('b', 0x0B),
    #[cfg(target_os = "macos")]
    ('q', 0x0C),
    #[cfg(target_os = "macos")]
    ('w', 0x0D),
    #[cfg(target_os = "macos")]
    ('e', 0x0E),
    #[cfg(target_os = "macos")]
    ('r', 0x0F),
    #[cfg(target_os = "macos")]
    ('y', 0x10),
    #[cfg(target_os = "macos")]
    ('t', 0x11),
    #[cfg(target_os = "macos")]
    ('1', 0x12),
    #[cfg(target_os = "macos")]
    ('2', 0x13),
    #[cfg(target_os = "macos")]
    ('3', 0x14),
    #[cfg(target_os = "macos")]
    ('4', 0x15),
    #[cfg(target_os = "macos")]
    ('6', 0x16),
    #[cfg(target_os = "macos")]
    ('5', 0x17),
    #[cfg(target_os = "macos")]
    ('=', 0x18),
    #[cfg(target_os = "macos")]
    ('9', 0x19),
    #[cfg(target_os = "macos")]
    ('7', 0x1A),
    #[cfg(target_os = "macos")]
    ('-', 0x1B),
    #[cfg(target_os = "macos")]
    ('8', 0x1C),
    #[cfg(target_os = "macos")]
    ('0', 0x1D),
    #[cfg(target_os = "macos")]
    (']', 0x1E),
    #[cfg(target_os = "macos")]
    ('o', 0x1F),
    #[cfg(target_os = "macos")]
    ('u', 0x20),
    #[cfg(target_os = "macos")]
    ('[', 0x21),
    #[cfg(target_os = "macos")]
    ('i', 0x22),
    #[cfg(target_os = "macos")]
    ('p', 0x23),
    #[cfg(target_os = "macos")]
    ('l', 0x25),
    #[cfg(target_os = "macos")]
    ('j', 0x26),
    #[cfg(target_os = "macos")]
    ('\'', 0x27),
    #[cfg(target_os = "macos")]
    ('k', 0x28),
    #[cfg(target_os = "macos")]
    (';', 0x29),
    #[cfg(target_os = "macos")]
    ('\\', 0x2A),
    #[cfg(target_os = "macos")]
    (',', 0x2B),
    #[cfg(target_os = "macos")]
    ('/', 0x2C),
    #[cfg(target_os = "macos")]
    ('n', 0x2D),
    #[cfg(target_os = "macos")]
    ('m', 0x2E),
    #[cfg(target_os = "macos")]
    ('.', 0x2F),
    #[cfg(target_os = "macos")]
    ('`', 0x32),
    #[cfg(target_os = "macos")]
    (' ', 0x31),
    #[cfg(target_os = "linux")]
    ('a', 30),
    #[cfg(target_os = "linux")]
    ('s', 31),
    #[cfg(target_os = "linux")]
    ('d', 32),
    #[cfg(target_os = "linux")]
    ('f', 33),
    #[cfg(target_os = "linux")]
    ('h', 35),
    #[cfg(target_os = "linux")]
    ('g', 34),
    #[cfg(target_os = "linux")]
    ('z', 44),
    #[cfg(target_os = "linux")]
    ('x', 45),
    #[cfg(target_os = "linux")]
    ('c', 46),
    #[cfg(target_os = "linux")]
    ('v', 47),
    #[cfg(target_os = "linux")]
    ('b', 48),
    #[cfg(target_os = "linux")]
    ('q', 16),
    #[cfg(target_os = "linux")]
    ('w', 17),
    #[cfg(target_os = "linux")]
    ('e', 18),
    #[cfg(target_os = "linux")]
    ('r', 19),
    #[cfg(target_os = "linux")]
    ('y', 21),
    #[cfg(target_os = "linux")]
    ('t', 20),
    #[cfg(target_os = "linux")]
    ('1', 2),
    #[cfg(target_os = "linux")]
    ('2', 3),
    #[cfg(target_os = "linux")]
    ('3', 4),
    #[cfg(target_os = "linux")]
    ('4', 5),
    #[cfg(target_os = "linux")]
    ('6', 7),
    #[cfg(target_os = "linux")]
    ('5', 6),
    #[cfg(target_os = "linux")]
    ('=', 13),
    #[cfg(target_os = "linux")]
    ('9', 10),
    #[cfg(target_os = "linux")]
    ('7', 8),
    #[cfg(target_os = "linux")]
    ('-', 12),
    #[cfg(target_os = "linux")]
    ('8', 9),
    #[cfg(target_os = "linux")]
    ('0', 11),
    #[cfg(target_os = "linux")]
    (']', 27),
    #[cfg(target_os = "linux")]
    ('o', 24),
    #[cfg(target_os = "linux")]
    ('u', 22),
    #[cfg(target_os = "linux")]
    ('[', 26),
    #[cfg(target_os = "linux")]
    ('i', 23),
    #[cfg(target_os = "linux")]
    ('p', 25),
    #[cfg(target_os = "linux")]
    ('l', 38),
    #[cfg(target_os = "linux")]
    ('j', 36),
    #[cfg(target_os = "linux")]
    ('\'', 40),
    #[cfg(target_os = "linux")]
    ('k', 37),
    #[cfg(target_os = "linux")]
    (';', 39),
    #[cfg(target_os = "linux")]
    ('\\', 43),
    #[cfg(target_os = "linux")]
    (',', 51),
    #[cfg(target_os = "linux")]
    ('/', 53),
    #[cfg(target_os = "linux")]
    ('n', 49),
    #[cfg(target_os = "linux")]
    ('m', 50),
    #[cfg(target_os = "linux")]
    ('.', 52),
    #[cfg(target_os = "linux")]
    ('`', 41),
    #[cfg(target_os = "linux")]
    (' ', 57),
];

/// Shifted characters and the unshifted character on the same key.
const SHIFTED: &[(char, char)] = &[
    ('!', '1'),
    ('@', '2'),
    ('#', '3'),
    ('$', '4'),
    ('%', '5'),
    ('^', '6'),
    ('&', '7'),
    ('*', '8'),
    ('(', '9'),
    (')', '0'),
    ('_', '-'),
    ('+', '='),
    ('{', '['),
    ('}', ']'),
    ('|', '\\'),
    (':', ';'),
    ('"', '\''),
    ('<', ','),
    ('>', '.'),
    ('?', '/'),
    ('~', '`'),
];

fn plain_keycode(character: char) -> Option<u16> {
    PLAIN.iter().find(|(candidate, _)| *candidate == character).map(|(_, keycode)| *keycode)
}

/// Looks up the keystroke that produces `character`, if it has a key.
pub(crate) fn stroke_for_char(character: char) -> Option<KeyStroke> {
    let lower = character.to_ascii_lowercase();
    if let Some(keycode) = plain_keycode(lower) {
        return Some(KeyStroke { keycode, needs_shift: character.is_ascii_uppercase() });
    }
    let (_, base) = SHIFTED.iter().find(|(shifted, _)| *shifted == character)?;
    plain_keycode(*base).map(|keycode| KeyStroke { keycode, needs_shift: true })
}

/// Keycode for a named key.
pub(crate) fn keycode_for_named(key: NamedKey) -> Option<u16> {
    #[cfg(target_os = "macos")]
    const FUNCTION_KEYS: [u16; 20] = [
        0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B, 0x71, 0x6A, 0x40,
        0x4F, 0x50, 0x5A,
    ];
    #[cfg(target_os = "linux")]
    const FUNCTION_KEYS: [u16; 20] =
        [59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88, 183, 184, 185, 186, 187, 188, 189, 190];
    let keycode = match key {
        NamedKey::Return => RETURN,
        NamedKey::Tab => TAB,
        #[cfg(target_os = "macos")]
        NamedKey::Space => 0x31,
        #[cfg(target_os = "linux")]
        NamedKey::Space => 57,
        #[cfg(target_os = "macos")]
        NamedKey::Delete => 0x33,
        #[cfg(target_os = "linux")]
        NamedKey::Delete => 14,
        #[cfg(target_os = "macos")]
        NamedKey::ForwardDelete => 0x75,
        #[cfg(target_os = "linux")]
        NamedKey::ForwardDelete => 111,
        #[cfg(target_os = "macos")]
        NamedKey::Escape => 0x35,
        #[cfg(target_os = "linux")]
        NamedKey::Escape => 1,
        #[cfg(target_os = "macos")]
        NamedKey::Left => 0x7B,
        #[cfg(target_os = "linux")]
        NamedKey::Left => 105,
        #[cfg(target_os = "macos")]
        NamedKey::Right => 0x7C,
        #[cfg(target_os = "linux")]
        NamedKey::Right => 106,
        #[cfg(target_os = "macos")]
        NamedKey::Down => 0x7D,
        #[cfg(target_os = "linux")]
        NamedKey::Down => 108,
        #[cfg(target_os = "macos")]
        NamedKey::Up => 0x7E,
        #[cfg(target_os = "linux")]
        NamedKey::Up => 103,
        #[cfg(target_os = "macos")]
        NamedKey::Home => 0x73,
        #[cfg(target_os = "linux")]
        NamedKey::Home => 102,
        #[cfg(target_os = "macos")]
        NamedKey::End => 0x77,
        #[cfg(target_os = "linux")]
        NamedKey::End => 107,
        #[cfg(target_os = "macos")]
        NamedKey::PageUp => 0x74,
        #[cfg(target_os = "linux")]
        NamedKey::PageUp => 104,
        #[cfg(target_os = "macos")]
        NamedKey::PageDown => 0x79,
        #[cfg(target_os = "linux")]
        NamedKey::PageDown => 109,
        NamedKey::F(number) => *FUNCTION_KEYS.get(usize::from(number).checked_sub(1)?)?,
    };
    Some(keycode)
}

/// Looks up the keystroke for a chord's key.
pub(crate) fn stroke_for_key(key: Key) -> Option<KeyStroke> {
    match key {
        Key::Char(character) => stroke_for_char(character),
        Key::Named(named) => {
            keycode_for_named(named).map(|keycode| KeyStroke { keycode, needs_shift: false })
        }
    }
}

/// Each modifier set in `modifiers`, as its keycode and a single-modifier value, in press order.
pub(crate) fn modifier_parts(modifiers: Modifiers) -> Vec<(u16, Modifiers)> {
    let none = Modifiers::default();
    [
        (modifiers.control, CONTROL, Modifiers { control: true, ..none }),
        (modifiers.option, OPTION, Modifiers { option: true, ..none }),
        (modifiers.shift, SHIFT, Modifiers { shift: true, ..none }),
        (modifiers.command, COMMAND, Modifiers { command: true, ..none }),
        (modifiers.function, FUNCTION, Modifiers { function: true, ..none }),
    ]
    .into_iter()
    .filter_map(|(is_set, keycode, single)| is_set.then_some((keycode, single)))
    .collect()
}

/// Keycodes of the modifier keys set in `modifiers`, in press order.
pub(crate) fn modifier_keycodes(modifiers: Modifiers) -> Vec<u16> {
    modifier_parts(modifiers).into_iter().map(|(keycode, _)| keycode).collect()
}

/// Named system shortcuts and their default macOS key chords.
///
/// These are the factory defaults. A user who rebinds one in System Settings will get the
/// wrong key until the live bindings are read from the system.
#[cfg(target_os = "macos")]
const HOTKEYS: &[(&str, &str)] = &[
    ("spotlight", "cmd+space"),
    ("spotlight_window", "opt+cmd+space"),
    ("app_switcher", "cmd+tab"),
    ("mission_control", "ctrl+up"),
    ("application_windows", "ctrl+down"),
    ("show_desktop", "f11"),
    ("space_left", "ctrl+left"),
    ("space_right", "ctrl+right"),
    ("character_viewer", "ctrl+cmd+space"),
    ("look_up_word", "ctrl+cmd+d"),
    ("next_input_source", "ctrl+opt+space"),
    ("previous_input_source", "ctrl+space"),
    ("screenshot", "shift+cmd+3"),
    ("screenshot_to_clipboard", "ctrl+shift+cmd+3"),
    ("screenshot_region", "shift+cmd+4"),
    ("screenshot_region_to_clipboard", "ctrl+shift+cmd+4"),
    ("focus_menu_bar", "ctrl+f2"),
    ("focus_dock", "ctrl+f3"),
    ("focus_application_window", "ctrl+f4"),
    ("focus_toolbar", "ctrl+f5"),
    ("focus_floating_window", "ctrl+f6"),
    ("focus_status_items", "ctrl+f8"),
    ("focus_next_window", "cmd+`"),
    ("toggle_dock_autohide", "opt+cmd+d"),
    ("help", "shift+cmd+/"),
];

#[cfg(target_os = "linux")]
const HOTKEYS: &[(&str, &str)] =
    &[("app_switcher", "opt+tab"), ("show_desktop", "cmd+d"), ("focus_next_window", "opt+tab")];

/// The default key chord for a named system shortcut.
pub(crate) fn hotkey_chord(name: &str) -> Option<&'static str> {
    HOTKEYS.iter().find(|(known, _)| *known == name).map(|(_, chord)| *chord)
}

#[cfg(test)]
mod tests {
    use super::*;
    use osd_command::KeyChord;

    #[test]
    fn maps_letters_digits_and_symbols() {
        assert_eq!(
            stroke_for_char('a'),
            Some(KeyStroke {
                keycode: if cfg!(target_os = "linux") { 30 } else { 0x00 },
                needs_shift: false
            })
        );
        assert_eq!(
            stroke_for_char('A'),
            Some(KeyStroke { keycode: if cfg!(target_os = "linux") { 30 } else { 0x00 }, needs_shift: true })
        );
        assert_eq!(
            stroke_for_char('5'),
            Some(KeyStroke { keycode: if cfg!(target_os = "linux") { 6 } else { 0x17 }, needs_shift: false })
        );
        assert_eq!(
            stroke_for_char('?'),
            Some(KeyStroke { keycode: if cfg!(target_os = "linux") { 53 } else { 0x2C }, needs_shift: true })
        );
        assert_eq!(stroke_for_char('é'), None);
    }

    #[test]
    fn table_has_no_duplicate_keycodes() {
        let mut keycodes: Vec<u16> = PLAIN.iter().map(|(_, keycode)| *keycode).collect();
        keycodes.sort_unstable();
        let before = keycodes.len();
        keycodes.dedup();
        assert_eq!(before, keycodes.len());
    }

    #[test]
    fn maps_named_keys() {
        #[cfg(target_os = "macos")]
        assert_eq!(keycode_for_named(NamedKey::Return), Some(0x24));
        #[cfg(target_os = "linux")]
        assert_eq!(keycode_for_named(NamedKey::Return), Some(28));
        #[cfg(target_os = "macos")]
        assert_eq!(keycode_for_named(NamedKey::F(1)), Some(0x7A));
        #[cfg(target_os = "linux")]
        assert_eq!(keycode_for_named(NamedKey::F(1)), Some(59));
        #[cfg(target_os = "macos")]
        assert_eq!(keycode_for_named(NamedKey::F(20)), Some(0x5A));
        #[cfg(target_os = "linux")]
        assert_eq!(keycode_for_named(NamedKey::F(20)), Some(190));
        assert_eq!(keycode_for_named(NamedKey::F(0)), None);
        assert_eq!(keycode_for_named(NamedKey::F(21)), None);
    }

    #[test]
    fn every_hotkey_is_a_valid_chord() {
        #[cfg(target_os = "macos")]
        let names = [
            "spotlight",
            "mission_control",
            "application_windows",
            "show_desktop",
            "character_viewer",
            "screenshot_region_to_clipboard",
            "app_switcher",
        ];
        #[cfg(target_os = "linux")]
        let names = ["app_switcher", "show_desktop", "focus_next_window"];
        for name in names {
            let chord = hotkey_chord(name).and_then(KeyChord::parse).expect(name);
            assert!(chord.key.and_then(stroke_for_key).is_some(), "{name}");
        }
        assert_eq!(hotkey_chord("teleport"), None);
    }

    #[test]
    fn orders_modifier_keycodes() {
        let modifiers = Modifiers { command: true, shift: true, ..Modifiers::default() };
        assert_eq!(modifier_keycodes(modifiers), vec![SHIFT, COMMAND]);
    }

    #[test]
    fn every_hotkey_chord_parses_and_maps_to_a_key() {
        for (name, chord) in HOTKEYS {
            let parsed = KeyChord::parse(chord).unwrap_or_else(|| panic!("{name}: {chord} does not parse"));
            let key = parsed.key.unwrap_or_else(|| panic!("{name}: {chord} has no key"));
            assert!(stroke_for_key(key).is_some(), "{name}: {chord} has no keycode");
        }
    }
}
