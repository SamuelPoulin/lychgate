//! The system's keyboard layout, so passwords are typed the way they were set. cage takes it
//! from `XKB_DEFAULT_*`.

const X11: &str = "/etc/X11/xorg.conf.d/00-keyboard.conf";
const VCONSOLE: &str = "/etc/vconsole.conf";
/// systemd's table from console keymaps to XKB, as `localectl` converts them.
const KBD_MODEL_MAP: &str = "/usr/share/systemd/kbd-model-map";

#[derive(Debug, Default, PartialEq)]
pub struct Keymap {
    pub layout: Option<String>,
    pub model: Option<String>,
    pub variant: Option<String>,
    pub options: Option<String>,
}

impl Keymap {
    /// The X11 layout `localectl` set, else the console keymap converted to XKB.
    pub fn system() -> Keymap {
        let read = |f| std::fs::read_to_string(f).unwrap_or_default();
        let x11 = Keymap::from_x11(&read(X11));
        if x11.layout.is_some() {
            return x11;
        }
        Keymap::from_console(&read(VCONSOLE), &read(KBD_MODEL_MAP))
    }

    /// `Option "XkbLayout" "fr"` lines.
    pub fn from_x11(text: &str) -> Keymap {
        let mut k = Keymap::default();
        for line in text.lines().filter(|l| l.trim_start().starts_with("Option")) {
            let words: Vec<&str> = line.split('"').map(str::trim).collect();
            let (Some(&key), Some(&value)) = (words.get(1), words.get(3)) else {
                continue;
            };
            let slot = match key {
                "XkbLayout" => &mut k.layout,
                "XkbModel" => &mut k.model,
                "XkbVariant" => &mut k.variant,
                "XkbOptions" => &mut k.options,
                _ => continue,
            };
            *slot = Some(value.to_string());
        }
        k
    }

    /// `KEYMAP=de-latin1` in vconsole.conf, looked up in kbd-model-map.
    pub fn from_console(vconsole: &str, map: &str) -> Keymap {
        let Some(keymap) = vconsole.lines().find_map(|l| l.trim().strip_prefix("KEYMAP=")) else {
            return Keymap::default();
        };
        let keymap = keymap.trim_matches(['"', '\'']);
        let Some(row) = map
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .find(|w| w.first() == Some(&keymap))
        else {
            return Keymap::default();
        };
        let field = |i: usize| row.get(i).filter(|v| **v != "-").map(|v| v.to_string());
        Keymap {
            layout: field(1),
            model: field(2),
            variant: field(3),
            options: field(4),
        }
    }

    /// Variables for cage, leaving any already set alone.
    pub fn env(&self) -> Vec<(&'static str, String)> {
        [
            ("XKB_DEFAULT_LAYOUT", &self.layout),
            ("XKB_DEFAULT_MODEL", &self.model),
            ("XKB_DEFAULT_VARIANT", &self.variant),
            ("XKB_DEFAULT_OPTIONS", &self.options),
        ]
        .into_iter()
        .filter(|(name, _)| std::env::var_os(name).is_none())
        .filter_map(|(name, v)| v.clone().map(|v| (name, v)))
        .collect()
    }
}
