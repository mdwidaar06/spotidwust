#!/usr/bin/env bash
# What a Mac does when an updated, ad-hoc signed app reads what the last version
# saved in the keychain. Pop-ups are off, so one that would show is error -25308.
set -uo pipefail
cd "$(mktemp -d)"
cat > k.c <<'C'
#include <Security/Security.h>
#include <CoreFoundation/CoreFoundation.h>
#include <stdio.h>
#include <string.h>
const char *BUILD = VERSION;
static const char *S = "spotidwid-try";
static OSStatus rd(const char *a) { UInt32 n = 0; void *p = 0; OSStatus r = SecKeychainFindGenericPassword(0, strlen(S), S, strlen(a), a, &n, &p, 0); if (!r) SecKeychainItemFreeContent(0, p); return r; }
static OSStatus openToAll(SecAccessRef *out) {
  OSStatus r = SecAccessCreate(CFSTR("spotidwid-try"), 0, out); if (r) return r;
  CFArrayRef list = 0; r = SecAccessCopyACLList(*out, &list); if (r) return r;
  for (CFIndex i = 0; i < CFArrayGetCount(list); i++) {
    SecACLRef acl = (SecACLRef)CFArrayGetValueAtIndex(list, i);
    CFArrayRef apps = 0; CFStringRef d = 0; SecKeychainPromptSelector sel = 0;
    CFArrayRef auth = SecACLCopyAuthorizations(acl);
    int owner = CFArrayContainsValue(auth, CFRangeMake(0, CFArrayGetCount(auth)), kSecACLAuthorizationChangeACL);
    r = SecACLCopyContents(acl, &apps, &d, &sel); if (r) return r;
    if (!owner) { r = SecACLSetContents(acl, 0, d, 0); if (r) return r; }
  }
  return 0;
}
static OSStatus mk(const char *a, int open) {
  if (!open) return SecKeychainAddGenericPassword(0, strlen(S), S, strlen(a), a, 5, "hello", 0);
  SecAccessRef acc = 0; OSStatus r = openToAll(&acc); if (r) return r;
  SecKeychainAttribute at[2] = {{kSecServiceItemAttr, strlen(S), (void *)S}, {kSecAccountItemAttr, strlen(a), (void *)a}};
  SecKeychainAttributeList l = {2, at};
  return SecKeychainItemCreateFromContent(kSecGenericPasswordItemClass, &l, 5, "hello", 0, acc, 0);
}
static OSStatus up(const char *a) { SecKeychainItemRef it = 0; OSStatus r = SecKeychainFindGenericPassword(0, strlen(S), S, strlen(a), a, 0, 0, &it); return r ? r : SecKeychainItemModifyAttributesAndData(it, 0, 6, "hello2"); }
static OSStatus rm(const char *a) { SecKeychainItemRef it = 0; OSStatus r = SecKeychainFindGenericPassword(0, strlen(S), S, strlen(a), a, 0, 0, &it); return r ? r : SecKeychainItemDelete(it); }
int main(int c, char **v) {
  SecKeychainSetUserInteractionAllowed(0);
  for (int i = 1; i + 1 < c; i += 2) {
    OSStatus r = !strcmp(v[i], "plain") ? mk(v[i+1], 0) : !strcmp(v[i], "open") ? mk(v[i+1], 1) : !strcmp(v[i], "read") ? rd(v[i+1]) : !strcmp(v[i], "update") ? up(v[i+1]) : rm(v[i+1]);
    printf("%s %-6s %-8s -> %d\n", BUILD, v[i], v[i+1], (int)r);
  }
}
C
for n in 1 2 3; do clang -Wno-deprecated-declarations -DVERSION="\"build$n\"" k.c -o b$n -framework Security -framework CoreFoundation && codesign -f -s - b$n; done
sw_vers -productVersion; security default-keychain
security create-keychain -p try try.keychain; security default-keychain -s try.keychain; security set-keychain-settings try.keychain; security unlock-keychain -p try try.keychain; security list-keychains -s try.keychain
./b1 plain old read old open new read new
./b2 read old update old read new update new read new
./b3 read new read old delete old read old delete new read new

# And the app's own code, as versions one after another.
[ -n "${APP:-}" ] || exit 0
cd "$APP"; set -e
exe=$(cargo test -p spotidwid-core --lib --no-run --message-format=json | jq -r 'select(.executable != null and .target.name == "spotidwid_core") | .executable' | tail -1)
for n in 1 2 3; do cp "$exe" "$TMPDIR/v$n"; codesign -f -s - -i "version$n" "$TMPDIR/v$n"; done
step() { echo "version$1 $2"; VAULT_STEP=$2 perl -e 'alarm 20; exec @ARGV' "$TMPDIR/v$1" one_version_after_another --ignored > out.txt 2>&1 || { echo "failed with $?"; tail -20 out.txt; return 1; }; grep "test result" out.txt; }
# It locks itself after five minutes otherwise, and building takes longer.
security unlock-keychain -p try try.keychain
step 1 old-saves; step 2 cannot; step 1 takes-over; step 2 takes-over
step 2 saves; step 3 reads; step 3 saves-again; step 1 reads-again; step 2 removes; step 3 cannot
echo "the app's own code is fine"
