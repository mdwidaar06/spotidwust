#!/usr/bin/env bash
# Whether the visualisers can hear another program on this Mac, and whether
# macOS still lets them after an update. The Mac is GitHub's and thrown away
# after: the permission a person would click is written down here instead.
set -uo pipefail
bad=0
say() { printf '[%s] %s\n' "$1" "$2"; [ "$1" != FAIL ] || bad=1; }
work="$(mktemp -d)"; id=com.dwidar.spotidwid.eartest; app=/Applications/Ears.app
sw_vers; csrutil status
system_profiler SPAudioDataType | head -30

python3 - "$work/tone.wav" <<'P'
import math, struct, sys, wave
w = wave.open(sys.argv[1], 'wb'); w.setparams((2, 2, 44100, 0, 'NONE', ''))
w.writeframes(b''.join(struct.pack('<hh', *[int(9000 * math.sin(i * 0.06))] * 2) for i in range(44100 * 16)))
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
hear() { # hear <name> [VAR=value]...
  local name="$1"; shift; : > "$work/log"; : > "$work/err"
  local vars=(--env "EARS_SOUND=$work/tone.wav"); for v in "$@"; do vars+=(--env "$v"); done
  local since; since="$(date '+%Y-%m-%d %H:%M:%S')"
  open -n -W "${vars[@]}" --stdout "$work/log" --stderr "$work/err" "$app" --args a_program_is_heard --ignored --nocapture 2> /dev/null &
  local o=$! n; for n in $(seq 20); do kill -0 $o 2> /dev/null || break; sleep 1
    if [ "$n" = 10 ]; then screencapture -x "$work/screen-$name.png"; pkill -0 -x ears && sample ears 1 2> /dev/null | grep -E 'ears|HAL|Audio|TCC|mach_msg|semaphore|xpc' | head -25 | cut -c1-150; fi
  done; kill $o 2> /dev/null; pkill -x ears; wait $o 2> /dev/null
  sed "s/^/$name: /" "$work/log" "$work/err" | grep -E 'programs|hears|panicked|step'
  sqlite3 "$db" "select service,auth_value,length(csreq) from access where client='$id'" | sed "s/^/$name: permission /"
  log show --start "$since" --style compact --predicate 'process == "tccd" and eventMessage contains "AudioCapture"' 2> /dev/null | cut -c1-330 > "$work/said"; tail -5 "$work/said"
  grep -q 'hears: true' "$work/log"
}
picture() { [ -f "$work/screen-$1.png" ] || return 0; sips -s format jpeg -s formatOptions 60 -Z 900 "$work/screen-$1.png" --out "$work/$1.jpg" > /dev/null; echo "base64 $1.jpg"; base64 -i "$work/$1.jpg" | fold -w 4000; echo "end $1.jpg"; }
hash() { codesign -d -r- "$app" 2>&1 | sed -n 's/^#* *designated => //p'; }

# An open question of macOS holds up everybody who asks after it.
calm() { pkill -x ears; pkill -x afplay; killall UserNotificationCenter tccd 2> /dev/null; sudo killall coreaudiod 2> /dev/null; sleep 3; }

deny() { sqlite3 "$db" "update access set auth_value=0 where client='$id'"; killall tccd 2> /dev/null; sleep 1; }
asked() { grep -q AUTHREQ_PROMPTING "$work/said"; }

test="$1"; same="identifier \"$id\""
make "$test" "$same"; calm; allow "$(hash)"
hear named && say PASS "once it's allowed it hears" || say FAIL "it's allowed and hears nothing"
make "$test" "$same"; hear named-updated && say PASS "an update still hears" || say FAIL "an update is deaf"
deny; hear denied && say FAIL "it hears though it may not" || say PASS "not allowed, it hears nothing"
asked && say INFO "and it's asked again by itself" || say INFO "and it isn't asked again by itself"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app"
(sleep 3; tccutil reset AudioCapture "$id"; echo "the reset: $?") & hear asked-again EARS_ASK=1; asked && say PASS "Ask again brings the question back while it runs" || say FAIL "Ask again brings no question"
calm; make "$test" ""; allow "$(hash)"; make "$test" "$same"
hear from-old && say INFO "allowed for a version signed the old way: hears" || say INFO "allowed for a version signed the old way: deaf"
asked && say PASS "and it's asked anew" || say FAIL "and it isn't asked anew"
for p in asked-again from-old; do picture $p; done
exit $bad
