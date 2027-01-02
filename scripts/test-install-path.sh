#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

marker='# >>> xtstack PATH >>>'
fail() { echo "install path test failed: $*" >&2; exit 1; }
has_block() { [ -f "$1" ] && grep -Fq "$marker" "$1"; }
block_count() { [ -f "$1" ] && grep -Fc "$marker" "$1" || true; }
assert_block() { has_block "$1" || fail "$2"; }
assert_no_block() { ! has_block "$1" || fail "leftover PATH block in $1"; }
assert_installed() { [ -x "$1" ] || fail "missing executable $1"; }

linux_stage="$tmp/linux"
mkdir -p "$linux_stage/bin" "$linux_stage/lib/xtstack/fonts" "$linux_stage/share/applications" \
  "$linux_stage/share/icons/hicolor/256x256/apps" \
  "$linux_stage/share/icons/hicolor/512x512/apps" \
  "$linux_stage/share/icons/hicolor/scalable/apps"
cp "$root/packaging/linux/install.sh" "$linux_stage/install.sh"
for file in lib/xtstack/xtstack-gui bin/xtstack; do
  printf '#!/bin/sh\necho xtstack test binary\n' > "$linux_stage/$file"
  chmod 755 "$linux_stage/$file"
done
printf 'Exec=old\n' > "$linux_stage/share/applications/dev.xtstack.app.desktop"
for file in \
  share/icons/hicolor/256x256/apps/dev.xtstack.app.png \
  share/icons/hicolor/512x512/apps/dev.xtstack.app.png \
  share/icons/hicolor/scalable/apps/dev.xtstack.app.svg; do
  : > "$linux_stage/$file"
done

source_path() {
  local shell=$1 home=$2
  local exe
  exe=$(command -v "$shell" || true)
  [ -n "$exe" ] || return 1
  case "$shell" in
    bash) env -i HOME="$home" PATH="/usr/bin:/bin" "$exe" --noprofile --norc -c '. "$HOME/.bashrc"; command -v xtstack' ;;
    zsh) env -i HOME="$home" PATH="/usr/bin:/bin" "$exe" -f -c '. "$HOME/.zshrc"; command -v xtstack' ;;
    sh|dash|ksh) env -i HOME="$home" PATH="/usr/bin:/bin" "$exe" -c '. "$HOME/.profile"; command -v xtstack' ;;
    tcsh) env -i HOME="$home" PATH="/usr/bin:/bin" "$exe" -f -c 'source "$HOME/.tcshrc"; which xtstack' ;;
    csh) env -i HOME="$home" PATH="/usr/bin:/bin" "$exe" -f -c 'source "$HOME/.cshrc"; which xtstack' ;;
    fish) env -i HOME="$home" PATH="/usr/bin:/bin" "$exe" --no-config -c 'source $HOME/.config/fish/config.fish; command -s xtstack' ;;
    *) return 1 ;;
  esac
}

check_linux_profile() {
  local shell=$1 profile=$2 home="$tmp/linux-home-$1"
  mkdir -p "$home"
  env HOME="$home" SHELL="/bin/$shell" PREFIX="$home/.local" PATH="/usr/bin:/bin" sh "$linux_stage/install.sh" >/dev/null
  assert_installed "$home/.local/bin/xtstack"
  assert_installed "$home/.local/bin/xtstack-gui"
  [ -d "$home/.local/lib/xtstack/fonts" ] || fail "$shell install has no fonts"
  assert_block "$home/$profile" "Linux $shell profile"
  if [ "$shell" = bash ]; then assert_block "$home/.bash_profile" "Linux bash login profile"; fi
  if command -v "$shell" >/dev/null 2>&1; then
    local found
    found=$(source_path "$shell" "$home") || fail "could not start $shell"
    [ "$found" = "$home/.local/bin/xtstack" ] || fail "$shell resolved '$found' instead of the temporary PATH entry"
  fi
  # Reinstalling must not duplicate the PATH block.
  env HOME="$home" SHELL="/bin/$shell" PREFIX="$home/.local" PATH="/usr/bin:/bin" sh "$linux_stage/install.sh" >/dev/null
  [ "$(block_count "$home/$profile")" = 1 ] || fail "$shell profile has duplicate PATH blocks"
  if [ "$shell" = bash ]; then [ "$(block_count "$home/.bash_profile")" = 1 ] || fail "bash login profile has duplicate PATH blocks"; fi
  env HOME="$home" SHELL="/bin/$shell" PREFIX="$home/.local" PATH="/usr/bin:/bin" sh "$linux_stage/install.sh" --uninstall >/dev/null
  [ ! -e "$home/.local/bin/xtstack" ] && [ ! -L "$home/.local/bin/xtstack-gui" ] && [ ! -e "$home/.local/lib/xtstack" ] || fail "$shell uninstall kept the programs"
  assert_no_block "$home/$profile"
  if [ "$shell" = bash ]; then assert_no_block "$home/.bash_profile"; fi
}

check_linux_profile bash .bashrc
check_linux_profile zsh .zshrc
check_linux_profile sh .profile
check_linux_profile tcsh .tcshrc
check_linux_profile csh .cshrc
check_linux_profile fish .config/fish/config.fish

# A temporary prefix and HOME with spaces must quote correctly and work from a clean PATH.
space_home="$tmp/linux home space"
mkdir -p "$space_home"
env HOME="$space_home" SHELL=/bin/bash PREFIX="$space_home/my apps" PATH="/usr/bin:/bin" sh "$linux_stage/install.sh" >/dev/null
assert_installed "$space_home/my apps/bin/xtstack"
assert_block "$space_home/.bashrc" "Linux profile with spaces"
found=$(source_path bash "$space_home") || fail "spaces: could not start bash"
[ "$found" = "$space_home/my apps/bin/xtstack" ] || fail "spaces: bash resolved '$found'"
env HOME="$space_home" SHELL=/bin/bash PREFIX="$space_home/my apps" PATH="/usr/bin:/bin" sh "$linux_stage/install.sh" --uninstall >/dev/null
assert_no_block "$space_home/.bashrc"

mac_stage="$tmp/macos-cli"
mkdir -p "$mac_stage"
cp "$root/packaging/macos/install.sh" "$mac_stage/install.sh"
cp "$root/packaging/macos/README.txt" "$mac_stage/README.txt"
cp "$linux_stage/bin/xtstack" "$mac_stage/xtstack"
chmod 755 "$mac_stage/xtstack"

mac_home="$tmp/macos-home"
mkdir -p "$mac_home"
env HOME="$mac_home" SHELL=/bin/zsh PREFIX="$mac_home/.local" PATH="/usr/bin:/bin" sh "$mac_stage/install.sh" >/dev/null
assert_installed "$mac_home/.local/bin/xtstack"
assert_block "$mac_home/.zshrc" "macOS zsh profile"
if command -v zsh >/dev/null 2>&1; then
  found=$(source_path zsh "$mac_home") || fail "macOS: could not start zsh"
  [ "$found" = "$mac_home/.local/bin/xtstack" ] || fail "macOS zsh resolved '$found'"
fi
env HOME="$mac_home" SHELL=/bin/zsh PREFIX="$mac_home/.local" PATH="/usr/bin:/bin" sh "$mac_stage/install.sh" >/dev/null
[ "$(block_count "$mac_home/.zshrc")" = 1 ] || fail "macOS zsh profile has duplicate PATH blocks"
env HOME="$mac_home" SHELL=/bin/zsh PREFIX="$mac_home/.local" PATH="/usr/bin:/bin" sh "$mac_stage/install.sh" --uninstall >/dev/null
[ ! -e "$mac_home/.local/bin/xtstack" ] || fail "macOS uninstall kept the binary"
assert_no_block "$mac_home/.zshrc"

# The copy inside the app bundle finds the CLI at Contents/MacOS/xtstack.
app="$tmp/XTStack.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$linux_stage/bin/xtstack" "$app/Contents/MacOS/xtstack"
cp "$root/packaging/macos/install.sh" "$app/Contents/Resources/install-cli.sh"
app_home="$tmp/macos-app-home"
mkdir -p "$app_home"
env HOME="$app_home" SHELL=/bin/bash PREFIX="$app_home/.local" PATH="/usr/bin:/bin" sh "$app/Contents/Resources/install-cli.sh" >/dev/null
assert_installed "$app_home/.local/bin/xtstack"
assert_block "$app_home/.bashrc" "macOS app CLI profile"

echo "install path: ok"
