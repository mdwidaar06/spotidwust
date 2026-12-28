//! The Mac's keychain, without a question. What an earlier version saved for
//! itself alone is taken over if macOS lets this one read it, and left alone
//! if not: then the person signs in once more.
use anyhow::{bail, Result};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;

/// Another name than before 0.8.1, so that those old ones are never written to.
const SERVICE: &str = "Spotidwid sign-in";
const BEFORE: &str = "Spotidwid";

type Ref = *const c_void;

#[repr(C)]
struct Attribute {
    tag: u32,
    length: u32,
    data: *const c_void,
}

#[repr(C)]
struct Attributes {
    count: u32,
    all: *const Attribute,
}

const CLASS: u32 = u32::from_be_bytes(*b"genp");
const SERVICE_TAG: u32 = u32::from_be_bytes(*b"svce");
const ACCOUNT_TAG: u32 = u32::from_be_bytes(*b"acct");
const UTF8: u32 = 0x0800_0100;
const UNLOCKED: u32 = 1;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecACLAuthorizationChangeACL: Ref;
    fn SecKeychainSetUserInteractionAllowed(state: u8) -> i32;
    fn SecKeychainGetStatus(keychain: Ref, status: *mut u32) -> i32;
    fn SecKeychainUnlock(keychain: Ref, length: u32, password: *const c_void, given: u8) -> i32;
    fn SecKeychainFindGenericPassword(keychains: Ref, service_length: u32, service: *const u8, account_length: u32, account: *const u8, length: *mut u32, data: *mut *mut c_void, item: *mut Ref) -> i32;
    fn SecKeychainItemFreeContent(attributes: Ref, data: *mut c_void) -> i32;
    fn SecKeychainItemCreateFromContent(class: u32, attributes: *const Attributes, length: u32, data: *const c_void, keychain: Ref, access: Ref, item: *mut Ref) -> i32;
    fn SecKeychainItemDelete(item: Ref) -> i32;
    fn SecAccessCreate(name: Ref, trusted: Ref, access: *mut Ref) -> i32;
    fn SecAccessCopyACLList(access: Ref, list: *mut Ref) -> i32;
    fn SecACLCopyAuthorizations(acl: Ref) -> Ref;
    fn SecACLCopyContents(acl: Ref, programs: *mut Ref, description: *mut Ref, prompt: *mut u16) -> i32;
    fn SecACLSetContents(acl: Ref, programs: Ref, description: Ref, prompt: u16) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(it: Ref);
    fn CFStringCreateWithBytes(allocator: Ref, bytes: *const u8, length: isize, encoding: u32, external: u8) -> Ref;
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFEqual(a: Ref, b: Ref) -> u8;
}

/// Let go of when it's dropped.
struct Owned(Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: it was given to us to let go of, and this does so once.
            unsafe { CFRelease(self.0) };
        }
    }
}

fn fine(status: i32) -> Result<()> {
    if status == 0 { Ok(()) } else { bail!("the Mac's keychain said {status}") }
}

/// One at a time, and with macOS told not to ask. Only a locked keychain it
/// may ask to unlock, once: that is about the whole Mac, not about this app.
fn quietly<T>(work: impl FnOnce() -> T) -> T {
    static ASKED: Mutex<bool> = Mutex::new(false);
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: a null keychain is the usual one, and no password is given.
    unsafe {
        let mut status = 0;
        if !*asked && SecKeychainGetStatus(null(), &mut status) == 0 && status & UNLOCKED == 0 {
            *asked = true;
            SecKeychainSetUserInteractionAllowed(1);
            SecKeychainUnlock(null(), 0, null(), 0);
        }
        SecKeychainSetUserInteractionAllowed(0);
    }
    work()
}

fn find(service: &str, name: &str) -> Result<Owned> {
    let mut item: Ref = null();
    // SAFETY: the names live through the call and have the lengths given.
    fine(unsafe { SecKeychainFindGenericPassword(null(), service.len() as u32, service.as_ptr(), name.len() as u32, name.as_ptr(), null_mut(), null_mut(), &mut item) })?;
    Ok(Owned(item))
}

fn value(service: &str, name: &str) -> Result<String> {
    let (mut length, mut data) = (0u32, null_mut());
    // SAFETY: as above. What it hands out is copied, then given back.
    unsafe {
        fine(SecKeychainFindGenericPassword(null(), service.len() as u32, service.as_ptr(), name.len() as u32, name.as_ptr(), &mut length, &mut data, null_mut()))?;
        if data.is_null() {
            return Ok(String::new());
        }
        let bytes = std::slice::from_raw_parts(data.cast::<u8>(), length as usize).to_vec();
        SecKeychainItemFreeContent(null(), data);
        Ok(String::from_utf8(bytes)?)
    }
}

/// Lets every program of this user read it, so that the next version can.
/// Who may read it stays for its maker to change.
fn for_all() -> Result<Owned> {
    // SAFETY: each thing is checked before it's used, and lives until the end.
    unsafe {
        let label = Owned(CFStringCreateWithBytes(null(), SERVICE.as_ptr(), SERVICE.len() as isize, UTF8, 0));
        let mut access = Owned(null());
        fine(SecAccessCreate(label.0, null(), &mut access.0))?;
        let mut list = Owned(null());
        fine(SecAccessCopyACLList(access.0, &mut list.0))?;
        for i in 0..CFArrayGetCount(list.0) {
            let acl = CFArrayGetValueAtIndex(list.0, i);
            let allows = Owned(SecACLCopyAuthorizations(acl));
            if allows.0.is_null() || (0..CFArrayGetCount(allows.0)).any(|n| CFEqual(CFArrayGetValueAtIndex(allows.0, n), kSecACLAuthorizationChangeACL) != 0) {
                continue;
            }
            let (mut programs, mut description, mut prompt) = (Owned(null()), Owned(null()), 0);
            fine(SecACLCopyContents(acl, &mut programs.0, &mut description.0, &mut prompt))?;
            fine(SecACLSetContents(acl, null(), description.0, 0))?;
        }
        Ok(access)
    }
}

pub fn read(name: &str) -> Option<String> {
    quietly(|| match value(SERVICE, name) {
        Ok(value) => Some(value),
        Err(_) => {
            let value = value(BEFORE, name).ok()?;
            let _ = save(name, &value);
            Some(value)
        }
    })
}

pub fn write(name: &str, value: &str) -> Result<()> {
    quietly(|| save(name, value))
}

fn save(name: &str, value: &str) -> Result<()> {
    let access = for_all()?;
    // Made anew each time: then it's this version's own, whichever made the last.
    delete(SERVICE, name);
    let attributes = [
        Attribute { tag: SERVICE_TAG, length: SERVICE.len() as u32, data: SERVICE.as_ptr().cast() },
        Attribute { tag: ACCOUNT_TAG, length: name.len() as u32, data: name.as_ptr().cast() },
    ];
    let attributes = Attributes { count: attributes.len() as u32, all: attributes.as_ptr() };
    // SAFETY: all of it lives through the call and has the lengths given.
    fine(unsafe { SecKeychainItemCreateFromContent(CLASS, &attributes, value.len() as u32, value.as_ptr().cast(), null(), access.0, null_mut()) })
}

fn delete(service: &str, name: &str) {
    if let Ok(item) = find(service, name) {
        // SAFETY: it was just found.
        unsafe { SecKeychainItemDelete(item.0) };
    }
}

pub fn remove(name: &str) {
    quietly(|| {
        delete(SERVICE, name);
        delete(BEFORE, name);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One step of `.github/scripts/mac-keychain.sh`, which runs them in
    /// copies of this program that macOS takes for different versions.
    #[test]
    #[ignore = "writes to the keychain"]
    fn one_version_after_another() {
        let step = std::env::var("VAULT_STEP").unwrap_or_default();
        let old = || keyring::Entry::new(BEFORE, "try").unwrap();
        match step.as_str() {
            "old-saves" => old().set_password("from 0.8.0").unwrap(),
            "takes-over" => assert_eq!(read("try").as_deref(), Some("from 0.8.0")),
            "cannot" => assert_eq!(read("try"), None),
            "saves" => write("try", "new").unwrap(),
            "reads" => assert_eq!(read("try").as_deref(), Some("new")),
            "saves-again" => {
                write("try", "newer").unwrap();
                assert_eq!(read("try").as_deref(), Some("newer"));
            }
            "reads-again" => assert_eq!(read("try").as_deref(), Some("newer")),
            "removes" => {
                remove("try");
                assert_eq!(read("try"), None);
            }
            _ => panic!("which step?"),
        }
    }
}
