#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
# bin/xtstack-gui is a link to the program in lib/xtstack, which has its fonts beside it.
files="bin/xtstack share/applications/dev.xtstack.app.desktop share/icons/hicolor/256x256/apps/dev.xtstack.app.png share/icons/hicolor/512x512/apps/dev.xtstack.app.png share/icons/hicolor/scalable/apps/dev.xtstack.app.svg"

marker_start='# >>> xtstack PATH >>>'
marker_end='# <<< xtstack PATH <<<'

sh_quote() {
  printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"
}

fish_quote() {
  printf "'%s'" "$(printf '%s' "$1" | sed "s/\\\\/\\\\\\\\/g; s/'/\\\\'/g")"
}

csh_quote() {
  printf '"%s"' "$(printf '%s' "$1" | sed 's/[\\"$!]/\\&/g')"
}

strip_block() {
  file=$1
  [ -f "$file" ] || return 0
  tmp="${file}.xtstack.$$"
  awk -v start="$marker_start" -v end="$marker_end" '
    $0 == start { skip = 1; next }
    $0 == end { skip = 0; next }
    !skip { print }
  ' "$file" > "$tmp" || { rm -f "$tmp"; return 1; }
  if cmp -s "$file" "$tmp"; then
    rm -f "$tmp"
  else
    cat "$tmp" > "$file"
    rm -f "$tmp"
  fi
}

append_block() {
  file=$1
  body=$2
  mkdir -p "$(dirname "$file")"
  strip_block "$file"
  if [ -f "$file" ] && [ -s "$file" ] && [ -n "$(tail -c 1 "$file" 2>/dev/null)" ]; then
    printf '\n' >> "$file"
  fi
  printf '%s\n%s\n%s\n' "$marker_start" "$body" "$marker_end" >> "$file"
}

register_profile() {
  file=$1
  style=$2
  bin_dir=$3
  case "$style" in
    fish)
      q=$(fish_quote "$bin_dir")
      body="if not contains -- $q \$PATH
    set -gx PATH $q \$PATH
end"
      ;;
    csh)
      q=$(csh_quote "$bin_dir")
      body="if ( ! \$?PATH ) setenv PATH \"\"
if ( \"\$PATH\" !~ *$q:* ) setenv PATH $q:\"\$PATH\""
      ;;
    *)
      q=$(sh_quote "$bin_dir")
      body="case \":\$PATH:\" in
  *:$q:*) ;;
  *) export PATH=$q:\"\$PATH\" ;;
esac"
      ;;
  esac
  append_block "$file" "$body"
}

detect_shell() {
  shell=${XTSTACK_SHELL:-${SHELL:-}}
  if [ -z "$shell" ] && command -v getent >/dev/null 2>&1; then
    shell=$(getent passwd "$(id -u)" 2>/dev/null | cut -d: -f7 || true)
  fi
  if [ -z "$shell" ] && command -v dscl >/dev/null 2>&1; then
    shell=$(dscl . -read "/Users/$(id -un)" UserShell 2>/dev/null | awk '{print $2}' || true)
  fi
  [ -n "$shell" ] || shell=/bin/sh
  basename "$shell"
}

register_path_profiles() {
  bin_dir=$1
  case "$(detect_shell)" in
    zsh)
      register_profile "$HOME/.zshrc" posix "$bin_dir"
      if [ -f "$HOME/.zprofile" ]; then register_profile "$HOME/.zprofile" posix "$bin_dir"; fi
      ;;
    bash)
      register_profile "$HOME/.bashrc" posix "$bin_dir"
      register_profile "$HOME/.bash_profile" posix "$bin_dir"
      ;;
    fish)
      register_profile "$HOME/.config/fish/config.fish" fish "$bin_dir"
      ;;
    tcsh)
      register_profile "$HOME/.tcshrc" csh "$bin_dir"
      if [ -f "$HOME/.cshrc" ]; then register_profile "$HOME/.cshrc" csh "$bin_dir"; fi
      ;;
    csh)
      register_profile "$HOME/.cshrc" csh "$bin_dir"
      ;;
    ksh)
      register_profile "$HOME/.profile" posix "$bin_dir"
      if [ -f "$HOME/.kshrc" ]; then register_profile "$HOME/.kshrc" posix "$bin_dir"; fi
      ;;
    *)
      register_profile "$HOME/.profile" posix "$bin_dir"
      ;;
  esac
}

remove_path_profiles() {
  for file in "$HOME/.profile" "$HOME/.bashrc" "$HOME/.bash_profile" "$HOME/.zshrc" "$HOME/.zprofile" "$HOME/.config/fish/config.fish" "$HOME/.cshrc" "$HOME/.tcshrc" "$HOME/.kshrc"; do
    strip_block "$file"
  done
}

if [ "${1:-}" = "--uninstall" ]; then
  for file in $files bin/xtstack-gui; do rm -f "$prefix/$file"; done
  rm -rf "$prefix/lib/xtstack"
  remove_path_profiles
  echo "Removed XTStack from $prefix. Your settings and saved PATs stay."
  exit 0
fi

for file in $files; do
  mkdir -p "$prefix/$(dirname "$file")"
  cp "$here/$file" "$prefix/$file"
done
rm -rf "$prefix/lib/xtstack"
mkdir -p "$prefix/lib"
cp -R "$here/lib/xtstack" "$prefix/lib/xtstack"
# An older version has a program here, not a link.
rm -f "$prefix/bin/xtstack-gui"
ln -s ../lib/xtstack/xtstack-gui "$prefix/bin/xtstack-gui"
chmod 755 "$prefix/lib/xtstack/xtstack-gui" "$prefix/bin/xtstack"
desktop="$prefix/share/applications/dev.xtstack.app.desktop"
sed "s|^Exec=.*|Exec=\"$prefix/bin/xtstack-gui\"|" "$desktop" > "$desktop.tmp"
mv "$desktop.tmp" "$desktop"
if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database -q "$prefix/share/applications" || true; fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then gtk-update-icon-cache -qtf "$prefix/share/icons/hicolor" || true; fi
register_path_profiles "$prefix/bin"
echo "Installed XTStack in $prefix. Start it from the app menu, run $prefix/bin/xtstack-gui, or use $prefix/bin/xtstack in a terminal"
echo "Added $prefix/bin to PATH in your shell profile. Open a new terminal to use xtstack."
