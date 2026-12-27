#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}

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
  rm -f "$prefix/bin/xtstack"
  remove_path_profiles
  echo "Removed XTStack CLI from $prefix. Your settings and saved PATs stay."
  exit 0
fi

source_bin=${XTSTACK_CLI:-}
if [ -z "$source_bin" ]; then
  for candidate in "$here/xtstack" "$here/../MacOS/xtstack" "/Applications/XTStack.app/Contents/MacOS/xtstack" "$HOME/Applications/XTStack.app/Contents/MacOS/xtstack"; do
    if [ -f "$candidate" ] && [ -x "$candidate" ]; then
      source_bin=$candidate
      break
    fi
  done
fi
if [ -z "$source_bin" ] || [ ! -f "$source_bin" ]; then
  echo "xtstack was not found next to $0. Extract the CLI tarball or install XTStack.app first." >&2
  exit 1
fi
mkdir -p "$prefix/bin"
cp "$source_bin" "$prefix/bin/xtstack"
chmod 755 "$prefix/bin/xtstack"
register_path_profiles "$prefix/bin"
echo "Installed the XTStack CLI in $prefix/bin/xtstack"
echo "Added $prefix/bin to PATH in your shell profile. Open a new terminal to use xtstack."
