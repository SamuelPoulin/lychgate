# Install

Needs [greetd](https://sr.ht/~kennylevinsen/greetd/) and [cage](https://github.com/cage-kiosk/cage). Wayland only.

```sh
scripts/install.sh
sudo systemctl disable ly@tty1 && sudo systemctl enable greetd   # or your current display manager
```

`/etc/lychgate/config.toml` takes `theme = "rushlight"`, `scale = 1.5` (default: from the screen's resolution), and `poweroff` and `reboot` commands for F1 and F2 (`["loginctl", "poweroff"]` by default). Themes of your own go in `/etc/lychgate/themes`.

The greeter logs to the journal (`journalctl -t lychgate`). If a session won't start, it says why in `~/.local/state/lychgate-session.log`.
