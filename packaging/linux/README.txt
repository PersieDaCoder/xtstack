ADO Hub for Linux

Install:    ./install.sh            (in ~/.local, no root)
Remove:     ./install.sh --uninstall
Run only:   ./bin/ado-hub
Demo data:  ./bin/ado-hub --demo

Needs:
- Wayland or X11, with libxkbcommon and libwayland-client or libX11/libxcb
- a Vulkan driver (mesa-vulkan-drivers on Debian and Ubuntu, mesa-vulkan-drivers on Fedora, vulkan-radeon, vulkan-intel or nvidia-utils on Arch)
- a running Secret Service for the PATs: GNOME Keyring or KWallet. Without one the app starts, but it cannot save a PAT.
- xdg-open, to open links

Settings: ~/.config/ado-hub (or XDG_CONFIG_HOME). PATs are only in the Secret Service.
