#!/usr/bin/env bash
# Whether the visualisers can hear another program on this Mac, and whether
# macOS still lets them after an update. The Mac is GitHub's and thrown away
# after: the permission a person would click is written down here instead.
set -uo pipefail
bad=0
say() { printf '[%s] %s\n' "$1" "$2"; [ "$1" != FAIL ] || bad=1; }
work="$(mktemp -d)"; id=com.dwidar.spotidwid.eartest; app="$work/Ears.app"
sw_vers; csrutil status
system_profiler SPAudioDataType | head -30

python3 - "$work/tone.wav" <<'P'
import math, struct, sys, wave
w = wave.open(sys.argv[1], 'wb'); w.setparams((2, 2, 44100, 0, 'NONE', ''))
w.writeframes(b''.join(struct.pack('<hh', *[int(9000 * math.sin(i * 0.06))] * 2) for i in range(44100 * 8)))
P

# make <what> <designated requirement or nothing>: an app with the test in it, signed like the real one.
make() {
  rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"; cp "$1" "$app/Contents/MacOS/ears"
  date +%s%N > "$app/Contents/Resources/build"
  cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>$id</string><key>CFBundleExecutable</key><string>ears</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleName</key><string>Ears</string><key>LSUIElement</key><true/><key>NSAudioCaptureUsageDescription</key><string>For the visualisers.</string></dict></plist>
P
  if [ -n "$2" ]; then codesign --force --sign - --requirements "=designated => $2" "$app"; else codesign --force --sign - "$app"; fi
  codesign -d -r- "$app" 2>&1 | tail -1
}
db="$HOME/Library/Application Support/com.apple.TCC/TCC.db"
allow() { # allow <requirement of what was allowed>
  local req; echo "$1" | csreq -r- -b "$work/req"; req="$(xxd -p "$work/req" | tr -d '\n')"
  sqlite3 "$db" "delete from access where client='$id'; insert into access (service,client,client_type,auth_value,auth_reason,auth_version,csreq,indirect_object_identifier_type,indirect_object_identifier,flags) values ('kTCCServiceAudioCapture','$id',0,2,2,1,X'$req',0,'UNUSED',0);" || say FAIL "the permission couldn't be written"
  killall tccd 2> /dev/null; sleep 1
}
hear() {
  : > "$work/log"; open -n -W --env "EARS_SOUND=$work/tone.wav" --stdout "$work/log" --stderr "$work/log" "$app" --args a_program_is_heard --ignored --nocapture &
  local o=$!; for _ in $(seq 40); do kill -0 $o 2> /dev/null || break; sleep 1; [ "$_" != 6 ] || screencapture -x "$work/screen-$1.png"; done; kill $o 2> /dev/null; pkill -x ears
  grep -E 'programs|hears|panicked' "$work/log" | sed "s/^/$1: /"
  sqlite3 "$db" "select service,auth_value,length(csreq) from access where client='$id'" | sed "s/^/$1: permission /"
  grep -q 'hears: Ok(true)' "$work/log"
}
picture() { [ -f "$work/screen-$1.png" ] || return 0; sips -s format jpeg -s formatOptions 60 -Z 900 "$work/screen-$1.png" --out "$work/$1.jpg" > /dev/null; echo "base64 $1.jpg"; base64 -i "$work/$1.jpg" | fold -w 4000; echo "end $1.jpg"; }
hash() { codesign -d -r- "$app" 2>&1 | sed -n 's/^#* *designated => //p'; }

test="$1"; same="identifier \"$id\""
make "$test" ""; hear unasked && say INFO "it hears without being allowed" || say INFO "silence before it's allowed"
old="$(hash)"; allow "$old"; hear allowed && say PASS "it hears once it's allowed" || say FAIL "it's allowed and hears nothing"
make "$test" ""; hear updated-as-before && say INFO "an update signed as before still hears" || say INFO "an update signed as before is deaf"
make "$test" "$same"; allow "$(hash)"; hear named && say PASS "signed by its name it hears" || say FAIL "signed by its name it's deaf"
make "$test" "$same"; hear named-updated && say PASS "and an update of that still hears" || say FAIL "and an update of that is deaf"
make "$test" "$same"; allow "$old"; hear from-old && say INFO "allowed for an old version: hears" || say INFO "allowed for an old version: deaf"
tccutil reset AudioCapture "$id"; hear reset && say INFO "after a reset: hears" || say INFO "after a reset: silence"
for p in unasked from-old reset; do picture $p; done
exit $bad
