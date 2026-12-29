//! What the keyboard and the clipboard send to the shell.

use gpui::{Keystroke, Modifiers};
use threeterm_core::Modes;

const ESC: u8 = 0x1b;

/// Bytes for the keys that do not write text, or `None` to leave the key to the system.
///
/// Text, including accents and `AltGr`, arrives later as characters, not as keys.
pub fn encode_key(keystroke: &Keystroke, modes: Modes) -> Option<Vec<u8>> {
    let modifiers = keystroke.modifiers;
    // The Windows key, `Alt+Space` and `Alt+F4` belong to the system.
    if modifiers.platform || (modifiers.alt && matches!(keystroke.key.as_str(), "space" | "f4")) {
        return None;
    }

    let bytes = match keystroke.key.as_str() {
        "enter" => vec![b'\r'],
        "escape" => vec![ESC],
        "backspace" if modifiers.control => vec![0x08],
        "backspace" => vec![0x7f],
        "tab" if modifiers.control => return None,
        "tab" if modifiers.shift => b"\x1b[Z".to_vec(),
        "tab" => vec![b'\t'],
        key => {
            if let Some(sequence) = encode_function_key(key, modifiers, modes) {
                // The sequence already includes the modifiers.
                return Some(sequence);
            }
            if modifiers.control {
                vec![control_byte(key)?]
            } else if modifiers.alt {
                let text = keystroke.key_char.as_deref().unwrap_or(key);
                // Other keys with a long name, such as `menu`, write nothing.
                if text.chars().count() != 1 {
                    return None;
                }
                text.as_bytes().to_vec()
            } else {
                return None;
            }
        }
    };

    Some(if modifiers.alt {
        [vec![ESC], bytes].concat()
    } else {
        bytes
    })
}

/// Arrows, navigation and function keys, as xterm sends them.
fn encode_function_key(key: &str, modifiers: Modifiers, modes: Modes) -> Option<Vec<u8>> {
    enum Code {
        Cursor(char),
        Function(char),
        Number(u8),
    }
    use Code::{Cursor, Function, Number};

    let code = match key {
        "up" => Cursor('A'),
        "down" => Cursor('B'),
        "right" => Cursor('C'),
        "left" => Cursor('D'),
        "home" => Cursor('H'),
        "end" => Cursor('F'),
        "f1" => Function('P'),
        "f2" => Function('Q'),
        "f3" => Function('R'),
        "f4" => Function('S'),
        "insert" => Number(2),
        "delete" => Number(3),
        "pageup" => Number(5),
        "pagedown" => Number(6),
        "f5" => Number(15),
        "f6" => Number(17),
        "f7" => Number(18),
        "f8" => Number(19),
        "f9" => Number(20),
        "f10" => Number(21),
        "f11" => Number(23),
        "f12" => Number(24),
        _ => return None,
    };

    let modifier = 1
        + u8::from(modifiers.shift)
        + 2 * u8::from(modifiers.alt)
        + 4 * u8::from(modifiers.control);
    let sequence = match (code, modifier) {
        (Cursor(letter), 1) if !modes.application_cursor => format!("\x1b[{letter}"),
        (Cursor(letter) | Function(letter), 1) => format!("\x1bO{letter}"),
        (Cursor(letter) | Function(letter), _) => format!("\x1b[1;{modifier}{letter}"),
        (Number(number), 1) => format!("\x1b[{number}~"),
        (Number(number), _) => format!("\x1b[{number};{modifier}~"),
    };
    Some(sequence.into_bytes())
}

/// The control character of `Ctrl` and a key.
fn control_byte(key: &str) -> Option<u8> {
    Some(match key {
        "space" | "@" | "2" => 0x00,
        "[" | "3" => 0x1b,
        "\\" | "4" => 0x1c,
        "]" | "5" => 0x1d,
        "^" | "6" => 0x1e,
        "_" | "/" | "7" => 0x1f,
        "8" => 0x7f,
        _ => match key.as_bytes() {
            [letter @ (b'a'..=b'z' | b'A'..=b'Z')] => letter & 0x1f,
            _ => return None,
        },
    })
}

/// Clipboard text made safe to send, with line breaks as the `Enter` key sends them.
///
/// Without control characters it cannot press keys or close a bracketed paste from inside.
pub fn clean_paste(text: &str) -> String {
    text.replace("\r\n", "\r")
        .replace('\n', "\r")
        .chars()
        .filter(|&c| !c.is_control() || matches!(c, '\r' | '\t'))
        .collect()
}

/// Bytes that paste text already cleaned by [`clean_paste`].
pub fn encode_paste(text: &str, modes: Modes) -> Vec<u8> {
    if modes.bracketed_paste {
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.as_bytes().to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes a key written as in GPUI's key bindings, such as `ctrl-shift-a`.
    fn encode(keystroke: &'static str) -> Option<String> {
        encode_with(keystroke, Modes::default())
    }

    fn encode_with(keystroke: &'static str, modes: Modes) -> Option<String> {
        let keystroke = Keystroke::parse(keystroke).unwrap();
        encode_key(&keystroke, modes).map(|bytes| String::from_utf8(bytes).unwrap())
    }

    #[track_caller]
    fn assert_encodes(keystroke: &'static str, expected: &str) {
        assert_eq!(encode(keystroke).as_deref(), Some(expected), "{keystroke}");
    }

    #[test]
    fn text_and_system_keys_are_left_to_the_system() {
        for key in [
            "a",
            "shift-a",
            "ñ",
            "space",
            "alt-space",
            "alt-f4",
            "ctrl-tab",
            "menu",
            "alt-menu",
        ] {
            assert_eq!(encode(key), None, "{key}");
        }
    }

    #[test]
    fn editing_keys() {
        assert_encodes("enter", "\r");
        assert_encodes("alt-enter", "\x1b\r");
        assert_encodes("escape", "\x1b");
        assert_encodes("backspace", "\x7f");
        assert_encodes("ctrl-backspace", "\x08");
        assert_encodes("alt-backspace", "\x1b\x7f");
        assert_encodes("tab", "\t");
        assert_encodes("shift-tab", "\x1b[Z");
    }

    #[test]
    fn control_and_alt_combinations() {
        assert_encodes("ctrl-c", "\x03");
        assert_encodes("ctrl-j", "\n");
        assert_encodes("ctrl-space", "\0");
        assert_encodes("ctrl-6", "\x1e");
        assert_encodes("ctrl-alt-a", "\x1b\x01");
        assert_encodes("alt-h", "\x1bh");
        assert_encodes("alt-ñ", "\x1bñ");
        assert_eq!(encode("ctrl-ñ"), None);
    }

    #[test]
    fn arrows_follow_the_application_mode_only_without_modifiers() {
        let application = Modes {
            application_cursor: true,
            ..Modes::default()
        };

        assert_encodes("up", "\x1b[A");
        assert_encodes("ctrl-left", "\x1b[1;5D");
        assert_encodes("shift-alt-end", "\x1b[1;4F");
        assert_eq!(
            encode_with("up", application).as_deref(),
            Some("\x1bOA"),
            "vim asks for this form"
        );
        assert_eq!(
            encode_with("ctrl-left", application).as_deref(),
            Some("\x1b[1;5D")
        );
    }

    #[test]
    fn function_and_navigation_keys() {
        assert_encodes("f1", "\x1bOP");
        assert_encodes("shift-f1", "\x1b[1;2P");
        assert_encodes("f5", "\x1b[15~");
        assert_encodes("ctrl-f12", "\x1b[24;5~");
        assert_encodes("delete", "\x1b[3~");
        assert_encodes("shift-pageup", "\x1b[5;2~");
    }

    #[test]
    fn paste_cannot_close_itself_or_press_keys() {
        let nested = clean_paste("a\x1b[20\x1b[201~1~\x03\u{9b}201~\tñ");

        assert_eq!(nested, "a[20[201~1~201~\tñ");
        let modes = Modes {
            bracketed_paste: true,
            ..Modes::default()
        };
        assert_eq!(
            encode_paste(&nested, modes),
            "\x1b[200~a[20[201~1~201~\tñ\x1b[201~".as_bytes()
        );
        assert_eq!(encode_paste("a", Modes::default()), b"a");
    }

    #[test]
    fn pasted_line_breaks_become_enter() {
        assert_eq!(clean_paste("a\r\nb\nc\rd"), "a\rb\rc\rd");
    }
}
