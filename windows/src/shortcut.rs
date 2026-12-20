//! Translate both saved Tauri accelerator names and GPUI key names into
//! virtual-key codes. MOD_NOREPEAT is applied only at registration.
use anyhow::{Result, bail, ensure};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Shortcut {
    pub modifiers: u32,
    pub key: u32,
}

impl Shortcut {
    pub fn parse(value: &str) -> Result<Self> {
        let mut parts = value.rsplit('+').map(str::trim);
        let key = key_code(parts.next().unwrap_or_default())?;
        let mut modifiers = 0;
        for token in parts {
            modifiers |= match token.to_ascii_lowercase().as_str() {
                "alt" => 1,
                "ctrl" | "control" | "commandorcontrol" | "cmdorcontrol" | "ctrlorcommand" => 2,
                "shift" => 4,
                _ => bail!("Use Ctrl, Alt or Shift with a key."),
            };
        }
        ensure!(modifiers != 0, "Hold Ctrl, Alt or Shift first.");
        Ok(Self { modifiers, key })
    }
}

fn key_code(input: &str) -> Result<u32> {
    let upper = input.to_ascii_uppercase();
    let key = upper.as_str();
    if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() {
        return Ok(key.as_bytes()[0].into());
    }
    if let Some(n) = key
        .strip_prefix('F')
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|n| (1..=24).contains(n))
    {
        return Ok(0x70 + n - 1);
    }
    if let Some(n) = key
        .strip_prefix("NUMPAD")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|n| *n < 10)
    {
        return Ok(0x60 + n);
    }
    Ok(match key {
        "BACKSPACE" => 8,
        "TAB" => 9,
        "ENTER" | "NUMPADENTER" => 13,
        "CAPSLOCK" => 20,
        "SPACE" => 32,
        "PAGEUP" => 33,
        "PAGEDOWN" => 34,
        "END" => 35,
        "HOME" => 36,
        "LEFT" | "ARROWLEFT" => 37,
        "UP" | "ARROWUP" => 38,
        "RIGHT" | "ARROWRIGHT" => 39,
        "DOWN" | "ARROWDOWN" => 40,
        "INSERT" => 45,
        "DELETE" => 46,
        "NUMPADMULTIPLY" => 106,
        "NUMPADADD" => 107,
        "NUMPADSUBTRACT" => 109,
        "NUMPADDECIMAL" => 110,
        "NUMPADDIVIDE" => 111,
        ";" | "SEMICOLON" => 186,
        "=" | "EQUAL" => 187,
        "," | "COMMA" => 188,
        "-" | "MINUS" => 189,
        "." | "PERIOD" => 190,
        "/" | "SLASH" => 191,
        "`" | "BACKQUOTE" => 192,
        "[" | "BRACKETLEFT" => 219,
        "\\" | "BACKSLASH" => 220,
        "]" | "BRACKETRIGHT" => 221,
        "'" | "QUOTE" => 222,
        _ => bail!("Choose a letter, number, function key or navigation key."),
    })
}

pub fn display(shortcut: &str) -> String {
    shortcut
        .split('+')
        .map(|token| match token {
            "CommandOrControl" | "CmdOrControl" | "CtrlOrCommand" | "Control" => "Ctrl",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_existing_shortcuts_and_gpui_keys() {
        assert_eq!(
            display(crate::settings::DEFAULT_SHORTCUT),
            "Ctrl + Shift + C"
        );
        assert_eq!(
            Shortcut::parse(crate::settings::DEFAULT_SHORTCUT).unwrap(),
            Shortcut {
                modifiers: 6,
                key: 67
            }
        );
        assert_eq!(
            Shortcut::parse("Ctrl+Alt+F12").unwrap(),
            Shortcut {
                modifiers: 3,
                key: 123
            }
        );
        assert_eq!(
            Shortcut::parse("Shift+ArrowLeft").unwrap(),
            Shortcut::parse("Shift+left").unwrap()
        );
        assert_eq!(Shortcut::parse("CmdOrControl+Numpad2").unwrap().key, 98);
        for bad in ["", "C", "Ctrl+Shift", "Alt+F25", "Ctrl++", "Ctrl+Unknown"] {
            assert!(Shortcut::parse(bad).is_err());
        }
    }
}
