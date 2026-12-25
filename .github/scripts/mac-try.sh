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

mount="$(mktemp -d)"
hdiutil attach "$dmg" -nobrowse -readonly -mountpoint "$mount" > /dev/null && say PASS "the disk image opens" || say FAIL "the disk image doesn't open"
[ -L "$mount/Applications" ] && say PASS "it has the link to Applications" || say FAIL "no link to Applications"
apps="$(mktemp -d)"; app="$apps/Spotidwid.app"
cp -R "$mount/Spotidwid.app" "$app"; hdiutil detach "$mount" > /dev/null
codesign --verify --strict "$app" 2>&1 && say PASS "the signature holds" || say FAIL "the signature is broken"
bin="$app/Contents/MacOS/spotidwid"
lipo -archs "$bin" | tee -a "$out/os.txt"
plutil -p "$app/Contents/Info.plist" > "$out/Info.txt"
otool -L "$bin" > "$out/libraries.txt"
grep -E '^\s+/(opt|usr/local)/' "$out/libraries.txt" && say FAIL "it needs libraries other Macs don't have" || say PASS "it needs only what every Mac has"

# try <name> <settings> <VAR=value>...: starts the app, takes a picture, measures and closes it.
try() {
  local name="$1" settings="$2"; shift 2
  local home; home="$(mktemp -d)"; mkdir -p "$home/config"; echo "$settings" > "$home/config/settings.json"
  local vars=(--env "SPOTIDWID_HOME=$home"); for v in "$@"; do vars+=(--env "$v"); done
  open -n "${vars[@]}" --stdout "$out/$name.log" --stderr "$out/$name.log" "$app"
  local pid=""; for _ in $(seq 20); do sleep 1; pid="$(pgrep -nf "$bin")"; [ -z "$pid" ] || break; done
  sleep 15
  screencapture -x "$out/$name.png"
  if [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null; then
    # Processor time over ten seconds, and memory.
    local a b; a="$(ps -o cputime= -p "$pid")"; sleep 10; b="$(ps -o cputime= -p "$pid")"
    say PASS "$name: runs; processor time $a, ten seconds later $b; memory $(( $(ps -o rss= -p "$pid") / 1024 )) MB"
    kill "$pid"; sleep 2; kill -9 "$pid" 2> /dev/null
  else
    say FAIL "$name: the app closed by itself"
  fi
  cp "$home/cache/spotidwid.log" "$out/$name-own.log" 2> /dev/null
  grep -iE "panicked|ERROR" "$out/$name.log" "$out/$name-own.log" 2> /dev/null | head -5
}

window='"window":{"x":40,"y":60,"width":1200,"height":720}'
try first "{\"ui\":{\"native\":{$window}}}"
try home "{\"ui\":{\"native\":{$window}}}" SPOTIDWID_DEMO=1
try settings "{\"ui\":{\"native\":{$window}}}" SPOTIDWID_DEMO=1 SPOTIDWID_DEMO_OPEN=settings
try sound "{\"ui\":{\"native\":{$window}}}" SPOTIDWID_DEMO=1 SPOTIDWID_DEMO_OPEN=settings,sound
try milkdrop "{\"ui\":{\"native\":{$window,\"milk\":{\"preset\":\"library:Ocean/martin - extreme heat\",\"behind\":true,\"strength\":1.0,\"every\":0}}}}" SPOTIDWID_DEMO=1
try small "{\"ui\":{\"native\":{$window,\"widget\":{\"position\":[610,80]}}}}" SPOTIDWID_DEMO=1 SPOTIDWID_DEMO_OPEN=mini,widget

cp ~/Library/Logs/DiagnosticReports/spotidwid* "$out/" 2> /dev/null && say FAIL "macOS wrote crash reports"
echo '=== Summary ==='; cat "$out/summary.txt"
exit "$bad"
