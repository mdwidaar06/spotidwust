#!/usr/bin/env bash
# The light-app budget on a Mac: start, memory and processor time of an app,
# in demo mode, while its window is seen and while another one covers it.
#
#   mac-measure.sh <name> <Spotidwid.app> [profile]
set -uo pipefail
name="$1"; app="$2"; bin="$app/Contents/MacOS/spotidwid"
here="$(mktemp -d)"
used() { ps -o cputime= -p "$1" | awk -F: '{ t = 0; for (i = 1; i <= NF; i++) t = t * 60 + $i; print t }'; }
busy() { local a b; a="$(used "$1")"; sleep 8; b="$(used "$1")"; echo "($b - $a) * 100 / 8" | bc; }

# A window over everything, for a while.
if [ ! -x /tmp/cover ]; then
  cat > /tmp/cover.swift <<'S'
import AppKit
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let window = NSWindow(contentRect: NSScreen.main!.frame, styleMask: .borderless, backing: .buffered, defer: false)
window.backgroundColor = .darkGray
window.isOpaque = true
window.level = .floating
window.orderFrontRegardless()
DispatchQueue.main.asyncAfter(deadline: .now() + 13) { exit(0) }
app.run()
S
  swiftc -o /tmp/cover /tmp/cover.swift
fi

# run <what> <settings> <VAR=value>...
run() {
  local what="$1" settings="$2"; shift 2
  local home; home="$(mktemp -d)"; mkdir -p "$home/config"; echo "$settings" > "$home/config/settings.json"
  local vars=(--env "SPOTIDWID_HOME=$home"); for v in "$@"; do vars+=(--env "$v"); done
  open -n "${vars[@]}" --stderr "$here/$what.log" "$app"
  local pid=""; for _ in $(seq 40); do pid="$(pgrep -nf "$bin")"; [ -z "$pid" ] || break; sleep 0.25; done
  [ -n "$pid" ] || { echo "$name $what: didn't start"; return; }
  if [ "$what" = quit ]; then
    sleep 5
    osascript -e "tell application \"$app\" to quit" 2>&1 | head -2
    sleep 3
    kill -0 "$pid" 2> /dev/null && echo "$name quit: it still runs" && kill -9 "$pid"
    [ -e "$home/config/starting" ] && echo "$name quit: the next start would go without the graphics card" || echo "$name quit: the next start is a normal one"
    return
  fi
  sleep 9
  local seen covered memory; seen="$(busy "$pid")"; memory=$(( $(ps -o rss= -p "$pid") / 1024 ))
  [ "${PROFILE:-}" = "" ] || { echo "::group::$name $what: busy with"; sample "$pid" 4 -file "$here/$what.txt" > /dev/null 2>&1; grep -A150 "Thread_.*main\|DispatchQueue_1" "$here/$what.txt" | cut -c1-190 | head -170; sed -n '/Sort by top of stack/,/Binary Images/p' "$here/$what.txt" | head -45; echo '::endgroup::'; }
  /tmp/cover & sleep 3; covered="$(busy "$pid")"; wait $!
  echo "$name $what: processor $seen % seen, $covered % covered; memory $memory MB"
  grep -h "start: \|graphics\|adapter\|keep up" "$here/$what.log" | sed -E 's/^\[[^ ]+ //' | head -12
  grep -c "between two pictures" "$here/$what.log" | sed "s/^/  stutters noted: /"
  kill "$pid"; sleep 1; kill -9 "$pid" 2> /dev/null
}

PROFILE="${3:-}"
window='"window":{"x":40,"y":60,"width":1200,"height":720},"motion":"on"'
run quit "{\"ui\":{\"native\":{$window}}}"
run first "{\"ui\":{\"native\":{$window}}}"
run playing "{\"ui\":{\"native\":{$window}}}" SPOTIDWID_DEMO=1
run plain "{\"ui\":{\"native\":{$window,\"look\":\"clean\",\"background\":\"solid\",\"visualiser\":\"off\",\"pulse\":false}}}" SPOTIDWID_DEMO=1
run milkdrop "{\"ui\":{\"native\":{$window,\"milk\":{\"preset\":\"library:Ocean/martin - extreme heat\",\"behind\":true,\"strength\":1.0,\"every\":0}}}}" SPOTIDWID_DEMO=1
exit 0
