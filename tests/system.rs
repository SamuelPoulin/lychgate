use lychgate::config::Config;
use lychgate::keyboard::Keymap;
use lychgate::system::{self, Last};

#[test]
fn sessions_skip_hidden_broken_and_uninstalled_ones_and_the_first_of_an_id_wins() {
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let write = |dir: usize, file: &str, entry: &str| {
        std::fs::write(dirs[dir].path().join(file), format!("[Desktop Entry]\n{entry}")).unwrap();
    };
    write(0, "sway.desktop", "Name=Sway\nExec=sway\n");
    write(0, "hidden.desktop", "Name=Hidden\nExec=x\nNoDisplay=true\n");
    write(0, "broken.desktop", "Name=Broken\n");
    write(0, "gone.desktop", "Name=Gone\nExec=x\nTryExec=/nonexistent/x\n");
    write(0, "notes.txt", "Name=Notes\nExec=x\n");
    write(1, "sway.desktop", "Name=Other Sway\nExec=sway2\n");
    write(
        1,
        "gnome.desktop",
        "Name=GNOME\nExec=gnome-session\nTryExec=/bin/sh\nDesktopNames=GNOME;\n",
    );
    let sessions = system::sessions_in(&dirs.each_ref().map(|d| d.path().to_path_buf()));
    let found: Vec<_> = sessions
        .iter()
        .map(|s| (s.id.as_str(), s.name.as_str(), s.desktops.as_str()))
        .collect();
    assert_eq!(found, [("gnome", "GNOME", "GNOME"), ("sway", "Sway", "")]);
}

#[test]
fn the_last_choice_reads_back() {
    assert_eq!(
        Last::parse("ada\ngnome\n"),
        Last {
            user: Some("ada".into()),
            session: Some("gnome".into())
        }
    );
    assert_eq!(Last::parse(""), Last::default());
}

#[test]
fn the_config_picks_a_theme_and_rejects_typos() {
    assert_eq!(Config::parse("").unwrap(), Config::default());
    assert_eq!(Config::default().poweroff, ["systemctl", "poweroff"]);
    assert_eq!(
        Config::parse("reboot = [\"shutdown\", \"-r\", \"now\"]")
            .unwrap()
            .reboot,
        ["shutdown", "-r", "now"]
    );
    assert_eq!(Config::parse("theme = \"rushlight\"").unwrap().theme, "rushlight");
    let config = Config::parse("[params.hagstone]\nROLL = -0.6\nTILT = 1").unwrap();
    assert_eq!(config.params("hagstone")["TILT"], 1.0);
    assert!(config.params("rushlight").is_empty());
    assert!(
        Config::parse("theem = \"rushlight\"")
            .unwrap_err()
            .to_string()
            .contains("theem")
    );
}

#[test]
fn big_screens_zoom_unless_the_compositor_scales() {
    let auto = Config::default();
    assert_eq!(auto.zoom(1080, 1.0), 1.0);
    assert_eq!(auto.zoom(1440, 1.0), 1.0);
    assert_eq!(auto.zoom(2160, 1.0), 2.0);
    assert_eq!(auto.zoom(2160, 2.0), 1.0);
    assert_eq!(Config::parse("scale = 1.5").unwrap().zoom(1080, 1.0), 1.5);
    // The settings preview draws auto as is, and a fixed size against it.
    assert_eq!(auto.over_auto(2160, 1.0), 1.0);
    assert_eq!(Config::parse("scale = 1").unwrap().over_auto(2160, 1.0), 0.5);
    assert_eq!(Config::parse("scale = 9").unwrap().over_auto(1080, 1.0), 4.0);
}

#[test]
fn the_keyboard_layout_comes_from_x11_else_the_console() {
    let x11 = "Section \"InputClass\"\n    Option \"XkbLayout\" \"fr\"\n    Option \"XkbVariant\" \"bepo\"\n    \
        # Option \"XkbModel\" \"pc105\"\nEndSection\n";
    assert_eq!(
        Keymap::from_x11(x11),
        Keymap {
            layout: Some("fr".into()),
            variant: Some("bepo".into()),
            ..Default::default()
        }
    );
    let map =
        "# comment\nde-latin1\tde\tpc105\t-\tterminate:ctrl_alt_bksp\nus\tus\tpc105\t-\tterminate:ctrl_alt_bksp\n";
    let de = Keymap::from_console("KEYMAP=de-latin1\n", map);
    assert_eq!(Keymap::from_console("KEYMAP='de-latin1'\n", map), de);
    assert_eq!((de.layout.as_deref(), de.variant), (Some("de"), None));
    assert_eq!(Keymap::from_console("FONT=x\n", map), Keymap::default());
    assert_eq!(Keymap::from_console("KEYMAP=nope\n", map), Keymap::default());
}
