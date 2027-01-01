#!/usr/bin/env bash
# Opens a built app on WPE WebKit under a headless Wayland compositor (sway on wlroots'
# headless backend, drawn by the processor) and drives it from outside: its identity, what
# its page drew, typing, a click, a resize, a second start with a link, closing, and what
# is still there on the next start. The page is wpe-page.ts.
#
#   tools/ci/linux/wpe-window.sh <built app> <identifier> <out> [<app with permission-page.ts>]
#
# The last one, when given, is opened after the first: its page is asked for notifications
# (allowed in the ready-made prompt) and for the location (never answered, so denied after
# a minute).
#
# Needs sway, grim, wtype, jq, ImageMagick, a C compiler with wayland-scanner and
# wlr-protocols (click.c), and a session bus (`dbus-run-session`). It is not a real
# desktop: no GPU, no input method, and no title bar of a compositor's own.
set -u
app=${1:?usage: wpe-window.sh <built app> <identifier> <out>} id=$2 out=$3 asking=${4:-}
mkdir -p "$out"
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-$(mktemp -d)}
chmod 700 "$XDG_RUNTIME_DIR"
report="$out/report.txt"
: > "$report"

failures=0
say() { echo "$*" | tee -a "$report"; }
ok() { say "ok   $*"; }
fail() { say "FAIL $*"; failures=$((failures + 1)); }
# until_true <seconds> <command...>: retries the command every 0.2 s.
until_true() {
  local deadline=$((SECONDS + $1)); shift
  until "$@"; do
    [ $SECONDS -ge $deadline ] && return 1
    sleep 0.2
  done
}

build=$(mktemp -d)
xml=$(pkg-config --variable=pkgdatadir wlr-protocols)/unstable/wlr-virtual-pointer-unstable-v1.xml
wayland-scanner client-header "$xml" "$build/virtual-pointer.h" &&
  wayland-scanner private-code "$xml" "$build/virtual-pointer.c" &&
  cc -Wall -Wextra -I "$build" -o "$build/click" "$(dirname "$0")/click.c" "$build/virtual-pointer.c" \
    $(pkg-config --cflags --libs wayland-client) || { fail "click.c did not build"; exit 1; }

cat > "$out/sway.conf" <<'CONF'
xwayland disable
output HEADLESS-1 resolution 1600x1000 position 0 0
default_border none
default_floating_border none
for_window [app_id=".*"] floating enable
CONF
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
  sway -c "$out/sway.conf" > "$out/sway.log" 2>&1 &
compositor=$!
pid=""
trap '[ -n "$pid" ] && kill "$pid" 2> /dev/null; kill "$compositor" 2> /dev/null' EXIT
ready() {
  SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock 2> /dev/null | head -1)
  WAYLAND_DISPLAY=$(cd "$XDG_RUNTIME_DIR" && ls -d wayland-? 2> /dev/null | head -1)
  export SWAYSOCK WAYLAND_DISPLAY
  [ -n "$SWAYSOCK" ] && [ -n "$WAYLAND_DISPLAY" ] && swaymsg -t get_version > /dev/null 2>&1
}
until_true 15 ready || { fail "the compositor did not start"; tail -20 "$out/sway.log"; exit 1; }
say "## $(sway --version), $(pacman -Q wpewebkit 2> /dev/null || echo 'WPE WebKit of this system')"

# The application's window, as the compositor sees it.
window() { swaymsg -t get_tree | jq -c '[.. | objects | select(.pid? != null and .app_id? != null)] | .[0] // empty'; }
windows() { swaymsg -t get_tree | jq '[.. | objects | select(.pid? != null and .app_id? != null)] | length'; }
title() { window | jq -r '.name // ""'; }
titled() { [[ "$(title)" == $1 ]]; }
shot() { grim "$out/$1.png" 2>> "$out/grim.log"; }
settled() { titled 'ci ready*' || titled 'ci failed*'; }
gone() { ! kill -0 "$pid" 2> /dev/null; }

start() { # start <log name>
  "$app" > "$out/$1.log" 2>&1 &
  pid=$!
}
wait_ready() { # wait_ready <log name> <runs>
  if until_true 60 settled && titled "ci ready runs=$2 *"; then ok "$1: $(title)"; return 0; fi
  fail "$1: title '$(title)'"
  gone && say "     the program ended"
  shot "$1-failed"; tail -30 "$out/$1.log" | tee -a "$report"
  return 1
}
finish() { # finish <what closed it>: the program must end by itself, with 0
  if until_true 15 gone; then
    wait "$pid"; local status=$?
    if [ $status = 0 ]; then ok "$1 closed it: exit 0"; else fail "$1: exit $status"; fi
  else
    fail "$1: still running after 15 s"; kill "$pid"
  fi
  pid=""
}

start first
if wait_ready first 1; then
  app_id=$(window | jq -r .app_id)
  if [ "$app_id" = "$id" ]; then ok "app_id: $app_id"; else fail "app_id: '$app_id', not '$id'"; fi

  read -r x y w h < <(window | jq -r '.rect | "\(.x) \(.y) \(.width) \(.height)"')
  say "     window $w x $h at $x,$y"
  shot first
  colour=$(magick "$out/first.png" -format "%[hex:p{$((x + w - 40)),$((y + h - 40))}]" info: 2>&1)
  case "$colour" in
    0A84FF*) ok "the page is on the screen: #$colour" ;;
    *) fail "the page's colour is not on the screen: $colour" ;;
  esac

  swaymsg "[app_id=\"$id\"] focus" > /dev/null
  # The pause: the virtual keyboard's keymap reaches the page before the first key.
  wtype -s 500 'ğüşİ@' 2>> "$out/wtype.log"
  if until_true 5 titled 'ci typed ğüşİ@'; then ok "typing: $(title)"; else fail "typing: '$(title)'"; fi

  "$build/click" $((x + 100)) $((y + 110)) 1600 1000 2>&1 | tee -a "$report"
  if until_true 5 titled 'ci click'; then ok "a click"; else fail "a click: '$(title)'"; fi

  swaymsg "[app_id=\"$id\"] resize set width 900 px height 600 px" > /dev/null
  if until_true 5 titled 'ci size 900x600'; then ok "a resize: $(title)"; else fail "a resize: '$(title)'"; fi

  timeout 20 "$app" leptonci://from/outside > "$out/second.log" 2>&1
  status=$?
  if [ $status = 0 ] && until_true 5 titled 'ci opened leptonci://from/outside' && [ "$(windows)" = 1 ]; then
    ok "a second start handed its link over and ended"
  else
    fail "a second start: exit $status, $(windows) window(s), title '$(title)'"
  fi
  shot last

  swaymsg "[app_id=\"$id\"] kill" > /dev/null
  finish "the compositor's close"

  start again
  if wait_ready again 2; then
    # The page's process ended from outside: opened again with what it had kept; the
    # fourth time within a minute the window says so instead (recovery.zig).
    timeout 20 "$app" leptonci://keep/draft > "$out/keep.log" 2>&1
    until_true 5 titled 'ci keep draft' || fail "keep: '$(title)'"
    untitled() { ! titled 'ci *'; }
    for run in 3 4 5; do
      pkill -9 -f WPEWebProcess
      if until_true 30 titled "ci ready runs=$run kept=draft *"; then ok "the page's process ended: $(title)"; else fail "ended, run $run: '$(title)'"; fi
    done
    shot recovered
    pkill -9 -f WPEWebProcess
    if until_true 10 untitled; then ok "ended a fourth time: the window says so ('$(title)')"; else fail "a fourth end: '$(title)'"; fi
    sleep 1
    shot stopped
    swaymsg "[app_id=\"$id\"] focus" > /dev/null
    wtype -s 500 -k Return 2>> "$out/wtype.log"
    if until_true 30 titled "ci ready runs=6 kept=draft *"; then ok "Enter on Try again opened the page: $(title)"; else fail "try again: '$(title)'"; fi
    swaymsg "[app_id=\"$id\"] kill" > /dev/null
    finish "the second close"
  fi
fi

if [ -n "$asking" ]; then
  app=$asking
  start asking
  if until_true 30 titled 'PERM-WAIT click*'; then
    say "     without a click: $(title)"
    read -r x y w h < <(window | jq -r '.rect | "\(.x) \(.y) \(.width) \(.height)"')
    "$build/click" $((x + w / 2)) $((y + h / 2)) 1600 1000 2>&1 | tee -a "$report"
  fi
  if until_true 10 titled 'PERM-WAIT prompt notifications'; then
    # Open in the page is not yet on the screen: its backdrop darkens the page's corner.
    shot prompt-at-once
    read -r x y w h < <(window | jq -r '.rect | "\(.x) \(.y) \(.width) \(.height)"')
    corner() {
      shot prompt
      magick "$out/prompt.png" -format "%[hex:p{$((x + 20)),$((y + h - 20))}]" info:
    }
    darkened() { [[ "$(corner)" != FFFFFF* ]]; }
    if until_true 10 darkened; then ok "the prompt is on the screen: corner #$(corner)"; else fail "the prompt is not drawn"; fi
    # "Don't allow" has the focus: Tab to "Allow", Enter.
    wtype -s 500 -k Tab -s 200 -k Return 2>> "$out/wtype.log"
  else
    fail "no prompt for notifications: '$(title)'"
  fi
  if until_true 90 titled 'PERM *'; then say "     $(title)"; else fail "permissions: '$(title)'"; fi
  asked=$(title)
  has() { case " $asked " in *" $1 "*) ok "$2" ;; *) fail "$2: no '$1'" ;; esac; }
  has 'notifications=granted' "Tab and Enter in the prompt allowed notifications"
  has 'state=granted' "Notification.permission says so"
  has 'asked=notifications@unknown,geolocation@unknown' "each request reached the page once"
  has 'geolocation=1' "an unanswered request is denied"
  has 'expired=true' "the page is told that the minute is up"
  has 'prompts=2' "a prompt was drawn for each"
  has 'left=0' "the unanswered one went away"
  has 'unhandled=none' "an answer after it does no harm"
  swaymsg "[app_id=\"$id\"] kill" > /dev/null
  finish "the asking window's close"
fi

left=$(pgrep -fc 'WPE(Web|Network|GPU)Process' || true)
if [ "$left" = 0 ]; then ok "no engine process left"; else fail "$left engine process(es) left"; fi

if [ $failures = 0 ]; then say "## all checks passed"; else say "## $failures failed"; exit 1; fi
