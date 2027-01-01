#!/usr/bin/env bash
# Tries the Mac's disk image the way a person would: opens it, copies the app
# out, starts it through macOS and photographs it. The pictures, the app's logs
# and any crash reports land in $2.
#
#   mac-try.sh <disk image> <folder for the results>
set -uo pipefail
dmg="$1"; mkdir -p "$2"; out="$(cd "$2" && pwd)"
bad=0
say() { printf '[%s] %s\n' "$1" "$2" | tee -a "$out/summary.txt"; [ "$1" != FAIL ] || bad=1; }

sw_vers | tee "$out/os.txt"; uname -m | tee -a "$out/os.txt"

echo "reduce motion: $(defaults read com.apple.universalaccess reduceMotion 2> /dev/null || echo unset)" | tee -a "$out/os.txt"

mount="$(mktemp -d)"
hdiutil attach "$dmg" -nobrowse -readonly -mountpoint "$mount" > /dev/null && say PASS "the disk image opens" || say FAIL "the disk image doesn't open"
[ -L "$mount/Applications" ] && say PASS "it has the link to Applications" || say FAIL "no link to Applications"
apps="$(mktemp -d)"; app="$apps/Spotidwid.app"
cp -R "$mount/Spotidwid.app" "$app"; hdiutil detach "$mount" > /dev/null
codesign --verify --strict "$app" 2>&1 && say PASS "the signature holds" || say FAIL "the signature is broken"
bin="$app/Contents/MacOS/spotidwid"
lipo -archs "$bin" | tee -a "$out/os.txt"
plutil -p "$app/Contents/Info.plist" > "$out/Info.txt"
grep -q NSAudioCaptureUsageDescription "$out/Info.txt" && say PASS "it says why it wants to hear Soloist" || say FAIL "it doesn't say why it wants to hear Soloist"
# Only macOS 14.2 and later have it: an app that names it wouldn't open on older ones.
nm -arch all -u "$bin" 2> /dev/null | grep -q AudioHardwareCreateProcessTap && say FAIL "it wouldn't open before macOS 14.2" || say PASS "nothing in it needs macOS 14.2"
otool -L "$bin" > "$out/libraries.txt"
grep -E '^\s+/(opt|usr/local)/' "$out/libraries.txt" && say FAIL "it needs libraries other Macs don't have" || say PASS "it needs only what every Mac has"

# The processor time a process has used, in seconds.
used() { ps -o cputime= -p "$1" | awk -F: '{ t = 0; for (i = 1; i <= NF; i++) t = t * 60 + $i; print t }'; }

asks() { osascript -e "tell application \"System Events\" to tell (first process whose unix id is $1) to $2"; }
# Each window on the screen: its layer, place and size.
windows() { "$apps/click" windows "$1"; }
cat > "$apps/click.swift" <<'P'
import CoreGraphics
import Foundation
let a = CommandLine.arguments
if a[1] == "windows" {
    for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]] where (w["kCGWindowOwnerPID"] as! Int) == Int(a[2])! {
        let b = w["kCGWindowBounds"] as! [String: Any]
        // The icon is a window too.
        if (b["Height"] as! Double) > 60 { print("layer \(w["kCGWindowLayer"]!): \(b["X"]!) \(b["Y"]!) \(b["Width"]!) \(b["Height"]!)") }
    }
} else {
    let at = CGPoint(x: Double(a[1])!, y: Double(a[2])!)
    for type in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: .left)!.post(tap: .cghidEventTap)
        usleep(120_000)
    }
}
P
swiftc -o "$apps/click" "$apps/click.swift" || say FAIL "the test's own mouse doesn't work"

# try <name> <settings> <VAR=value>...: starts the app, takes a picture, measures and closes it.
try() {
  local name="$1" settings="$2"; shift 2
  local home; home="$(mktemp -d)"; mkdir -p "$home/config"; echo "$settings" > "$home/config/settings.json"
  local vars=(--env "SPOTIDWID_HOME=$home"); for v in "$@"; do vars+=(--env "$v"); done
  open -n "${vars[@]}" --stdout "$out/$name.log" --stderr "$out/$name.log" "$app"
  local pid=""; for _ in $(seq 20); do sleep 1; pid="$(pgrep -nf "$bin")"; [ -z "$pid" ] || break; done
  sleep 15
  if [ -n "${CLICK:-}" ]; then
    # Real clicks of the mouse on its icon in the menu bar, as a person would.
    local icon; icon="$(asks "$pid" 'get {position, size} of menu bar item 1 of menu bar 2')"; echo "$name: the icon is at $icon"
    local x y w h; IFS=', ' read -r x y w h <<< "$icon"; x=$((x + w / 2)); y=$((y + h / 2))
    "$apps/click" "$x" "$y"; sleep 4; screencapture -x "$out/$name-open.png"
    windows "$pid" | tee "$out/$name-windows.txt"
    [ "$(windows "$pid" | wc -l)" -eq 2 ] && say PASS "$name: a click opens the player" || say FAIL "$name: a click opens no player"
    "$apps/click" "$x" "$y"; sleep 2; [ "$(windows "$pid" | wc -l)" -eq 1 ] && say PASS "$name: another click closes it" || say FAIL "$name: another click doesn't close it"
    "$apps/click" "$x" "$y"; sleep 2; [ "$(windows "$pid" | wc -l)" -eq 2 ] && say PASS "$name: and opens it again" || say FAIL "$name: it doesn't open again"
    "$apps/click" $((x - 420)) 40; sleep 2; [ "$(windows "$pid" | wc -l)" -eq 1 ] && say PASS "$name: a click elsewhere closes it" || say FAIL "$name: a click elsewhere doesn't close it"
    "$apps/click" "$x" "$y"; sleep 3
  fi
  screencapture -x "$out/$name.png"
  if [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null; then
    # Processor time over ten seconds, and memory.
    local a b; a="$(used "$pid")"; sleep 10; b="$(used "$pid")"
    local busy; busy="$(echo "($b - $a) * 10 / 1" | bc)"
    # Nothing plays on the first screen: it has to be all but idle.
    [ "$name" != first ] || [ "$busy" -le 10 ] || say FAIL "first: busy without a reason"
    say PASS "$name: runs; processor $busy %, ${a} s since the start; memory $(( $(ps -o rss= -p "$pid") / 1024 )) MB"
    # What it is busy with, and how often macOS tells it something.
    sample "$pid" 2 -file "$out/$name-sample.txt" > /dev/null 2>&1
    kill "$pid"; sleep 2; kill -9 "$pid" 2> /dev/null
  else
    say FAIL "$name: the app closed by itself"
  fi
  cp "$home/cache/spotidwid.log" "$out/$name-own.log" 2> /dev/null
  echo "::group::$name: log"
  sed -E 's/^\[[^ ]+ //; s/0x[0-9a-f]+/0x/g' "$out/$name.log" | sort | uniq -c | sort -rn | cut -c1-260 | head -${LINES_SHOWN:-25}
  echo '::endgroup::'
  if [ -s "$out/$name-sample.txt" ]; then
    echo "::group::$name: busy with"
    sed -n '/Sort by top of stack/,/Binary Images/p' "$out/$name-sample.txt" | head -25
    echo '::endgroup::'
  fi
  [ ! -f "$out/$name-open.png" ] || mv "$out/$name-open.png" "$out/$name.png"
  # Artifacts can't be downloaded from everywhere: a smaller picture goes into the log.
  sips -s format jpeg -s formatOptions 70 -Z 1100 "$out/$name.png" --out "$apps/$name.jpg" > /dev/null
  echo "::group::$name: picture"; echo "base64 $name.jpg"; base64 -i "$apps/$name.jpg" | fold -w 4000; echo "end $name.jpg"; echo '::endgroup::'
}

window='"window":{"x":40,"y":60,"width":1200,"height":720}'
try first "{\"ui\":{\"native\":{$window}}}"
LINES_SHOWN=40 try told "{\"ui\":{\"native\":{$window}}}" RUST_LOG=info,winit=trace
grep -B2 -A60 "Call graph" "$out/told-sample.txt" | cut -c1-200
try home "{\"ui\":{\"native\":{$window}}}" SPOTIDWID_DEMO=1
try settings "{\"ui\":{\"native\":{$window}}}" SPOTIDWID_DEMO=1 SPOTIDWID_DEMO_OPEN=settings
try sound "{\"ui\":{\"native\":{$window}}}" SPOTIDWID_DEMO=1 SPOTIDWID_DEMO_OPEN=settings,sound
try milkdrop "{\"ui\":{\"native\":{$window,\"motion\":\"on\",\"milk\":{\"preset\":\"library:Ocean/martin - extreme heat\",\"behind\":true,\"strength\":1.0,\"every\":0}}}}" SPOTIDWID_DEMO=1
try small "{\"ui\":{\"native\":{$window,\"widget\":{\"position\":[610,80]}}}}" SPOTIDWID_DEMO=1 SPOTIDWID_DEMO_OPEN=mini,widget

CLICK=1 try bar "{\"ui\":{\"native\":{$window,\"menu_bar\":{\"text\":\"both\"}}}}" SPOTIDWID_DEMO=1

cp ~/Library/Logs/DiagnosticReports/spotidwid* "$out/" 2> /dev/null && say FAIL "macOS wrote crash reports"
echo '=== Summary ==='; cat "$out/summary.txt"
exit "$bad"
