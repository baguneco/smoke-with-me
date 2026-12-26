# Hyprland Linux prototype

This host is intended to run the existing web wallpaper without Wallpaper
Engine. It is an experimental Hyprland/Wayland prototype, not a general Linux
desktop port; it needs a build and runtime smoke test with Qt WebEngine and
Hyprtoolkit installed before it can be treated as usable.

`main.cpp` owns startup, layer-surface setup and the Qt event pump.
`WallpaperClient.*` loads the page in a hidden `QWebEngineView`, forwards
pointer events and copies captured frames to the Hyprtoolkit canvas.
`Paths.*` handles the XDG data path.

## Requirements

- Hyprland running on Wayland
- CMake 3.25+, a C++23 compiler and pkg-config
- Qt 6.4+ with Widgets, WebEngineWidgets and its Wayland platform plugin
- Hyprtoolkit 0.8.0 or newer, Cairo development files, and Hyprtoolkit's other
  development dependencies installed (see the
  [official build instructions](https://github.com/hyprwm/hyprtoolkit))

Qt WebEngine still embeds Chromium; this change removes the separately
downloaded CEF SDK but does not guarantee a smaller memory footprint. Qt's
WebEngine runtime and Chromium notices are still required.

## Prepare dependencies

Install the compiler, CMake, pkg-config, Qt 6 WebEngine development packages,
and the development dependencies required by Hyprtoolkit for your Linux
distribution. Package names vary; typical names include:

- Debian/Ubuntu: `qt6-base-dev qt6-webengine-dev qt6-wayland`
- Fedora: `qt6-qtbase-devel qt6-qtwebengine-devel qt6-qtwayland`
- Arch Linux: `qt6-base qt6-webengine qt6-wayland`

Build and install Hyprtoolkit, for example into a local prefix:

```sh
git clone --recurse-submodules https://github.com/hyprwm/hyprtoolkit.git
cmake -S hyprtoolkit -B hyprtoolkit/build \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$HOME/.local"
cmake --build hyprtoolkit/build --parallel
cmake --install hyprtoolkit/build
export PKG_CONFIG_PATH="$HOME/.local/lib/pkgconfig:$HOME/.local/lib64/pkgconfig:${PKG_CONFIG_PATH:-}"
export LD_LIBRARY_PATH="$HOME/.local/lib:$HOME/.local/lib64:${LD_LIBRARY_PATH:-}"
pkg-config --modversion hyprtoolkit
```

## Build and run

From the repository root:

```sh
cmake -S linux -B /tmp/smoke-with-me-linux-build
cmake --build /tmp/smoke-with-me-linux-build
/tmp/smoke-with-me-linux-build/smoke-with-me-linux "$PWD/dist/index.html"
```

The command passes the already-built wallpaper HTML to the host. Run
`python3 build.py` first if `dist/index.html` is missing or stale. Press Ctrl+C
to exit. WebEngine profile data is stored under
`$XDG_DATA_HOME/smoke-with-me` (or `~/.local/share/smoke-with-me`).

## NixOS

The flake exports a package, `nix run` app, dev shell, and a NixOS module.
Add the repository to your system flake inputs:

```nix
inputs.smoke-with-me = {
  url = "github:baguneco/smoke-with-me";
  inputs.nixpkgs.follows = "nixpkgs";
};
```

Pass `inputs` to your NixOS modules, import the module, and enable the package:

```nix
nixosConfigurations.laptop = nixpkgs.lib.nixosSystem {
  system = "x86_64-linux";
  specialArgs = { inherit inputs; };
  modules = [
    inputs.smoke-with-me.nixosModules.default
    ./configuration.nix
  ];
};
```

In `configuration.nix`:

```nix
{ ... }: {
  programs.smoke-with-me.enable = true;
}
```

The module installs the `smoke-with-me` command and creates a per-user
`smoke-with-me.service`. NixOS installs the unit and its enablement symlink
during `nixos-rebuild`; no manual `systemctl enable` is needed. The service is
wanted by `graphical-session.target`, so a systemd-aware Hyprland session
(UWSM) starts it automatically after login. It runs as the logged-in user,
with access to that user's Wayland session, rather than as a root system
service.

After `nixos-rebuild switch`, check the service with:

```sh
systemctl --user status smoke-with-me.service
journalctl --user -u smoke-with-me.service
```

For a Hyprland session without UWSM, start the service manually from the
session or enable UWSM. You can also try the application directly with
`nix run github:baguneco/smoke-with-me`, or enter the native build environment
with `nix develop`.

## Current limitations

- Creates one background layer on the first output only.
- Qt WebEngine Widgets has no CEF-style off-screen paint callback here. The
  prototype captures the hidden view with `QWidget::grab()` and copies frames
  through Hyprtoolkit's CPU canvas; it may render blank or behave differently
  across Qt/Wayland backends and needs a real-session smoke test.
- Laptop performance and battery use must be measured before treating this as
  production-ready.
- HiDPI, output hotplug, click-through behavior, audio routing and resume after
  suspend need testing in a real Hyprland session.
- Tray, autostart, GUI settings and X11 are not implemented.
