#!/bin/sh
# Installs lychgate as greetd's greeter (`lychgate greet` starts cage with the system's keyboard). Run from the repo root; uses sudo for system paths.
# Safe to re-run to update: an existing lychgate config is left as it is.
set -eu

cargo build --release
sudo install -Dm755 target/release/lychgate /usr/local/bin/lychgate
sudo mkdir -p /usr/share/lychgate
sudo rm -rf /usr/share/lychgate/themes
sudo cp -r themes /usr/share/lychgate/themes
sudo install -dm755 -o greeter -g greeter /var/cache/lychgate

config=/etc/greetd/config.toml
if ! grep -qs lychgate "$config"; then
    [ -f "$config" ] && sudo cp -n "$config" "$config.orig"
    sudo tee "$config" >/dev/null <<EOF
[terminal]
vt = 1

[default_session]
command = "/usr/local/bin/lychgate greet"
user = "greeter"
EOF
fi

# Unlock GNOME's keyring with the login password, as GDM and ly do.
pam=/etc/pam.d/greetd
if ! grep -qs pam_gnome_keyring "$pam"; then
    sudo cp -n "$pam" "$pam.orig"
    sudo sed -i \
        -e '/^auth .*include/a -auth      optional     pam_gnome_keyring.so' \
        -e '/^session .*include/a -session   optional     pam_gnome_keyring.so auto_start' \
        "$pam"
fi

# Flush to disk now: a hard reset soon after can otherwise leave the greeter empty and unbootable.
sync
echo "installed. to switch: sudo systemctl disable <current display manager> && sudo systemctl enable greetd"
