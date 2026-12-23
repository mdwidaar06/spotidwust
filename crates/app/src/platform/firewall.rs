//! Lets other devices of the home network reach Spotify Soloist through the
//! Windows firewall, which is what choosing it on a phone the first time needs.
//! Windows asks the user first (it takes an administrator): Spotidwid starts
//! itself once more as one, with `--allow-soloist`, does only this and ends.
//! Nothing else of Spotidwid ever runs like that.
use std::path::Path;

/// The option that does it.
pub const OPTION: &str = "--allow-soloist";

/// Only ever a Soloist, by its full path: whatever else is asked for isn't let through.
fn fits(program: &Path) -> bool {
    program.is_absolute() && program.file_name().is_some_and(|name| name.eq_ignore_ascii_case("soloist.exe")) && !program.to_string_lossy().contains('"') && program.is_file()
}

/// What to tell Windows' `netsh`: first to forget what it knows about the
/// program (a "no" given earlier is stronger than any "yes"), then to let the
/// local network in.
fn orders(program: &Path) -> [Vec<String>; 2] {
    let program = format!("program={}", program.display());
    let order = |words: &[&str]| ["advfirewall", "firewall"].iter().chain(words).map(|word| word.to_string()).collect();
    [
        order(&["delete", "rule", "name=all", "dir=in", &program]),
        order(&["add", "rule", "name=Spotify Soloist (Spotidwid)", "dir=in", "action=allow", &program, "remoteip=localsubnet", "profile=any", "enable=yes"]),
    ]
}

/// Asks the user, by way of Windows, and does it. Blocks until it's done.
#[cfg(windows)]
pub fn ask(program: &Path) -> Result<(), String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    const FAILED: &str = "Windows didn't allow it. You can still choose Soloist in the Spotify app on this computer.";
    if !fits(program) {
        return Err(FAILED.into());
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let me = HSTRING::from(me.as_os_str());
    let options = HSTRING::from(format!("{OPTION} \"{}\"", program.display()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(me.as_ptr()),
        lpParameters: PCWSTR(options.as_ptr()),
        ..Default::default()
    };
    // SAFETY: the texts outlive the call, and the handle it gives is closed below.
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() { "Nothing was changed in the firewall.".into() } else { FAILED.into() });
        }
        let mut code = 1;
        WaitForSingleObject(info.hProcess, 30_000);
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        if code == 0 { Ok(()) } else { Err(FAILED.into()) }
    }
}

#[cfg(not(windows))]
pub fn ask(_: &Path) -> Result<(), String> {
    Err("That's only for Windows.".into())
}

/// Does it, as an administrator, and ends. Only if the program was started for that.
pub fn run_if_asked() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|arg| arg != OPTION) {
        return;
    }
    let program = std::path::PathBuf::from(args.next().unwrap_or_default());
    std::process::exit(if fits(&program) && allow(&program) { 0 } else { 1 });
}

#[cfg(windows)]
fn allow(program: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    // Windows' own, whatever the environment says.
    let mut system = [0u16; 260];
    // SAFETY: it writes at most as much as the buffer holds.
    let length = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut system)) } as usize;
    let Some(system) = system.get(..length).filter(|s| !s.is_empty()) else { return false };
    let netsh = Path::new(&String::from_utf16_lossy(system)).join("netsh.exe");
    // There may be nothing to forget: only the last answer counts.
    orders(program).map(|order| std::process::Command::new(&netsh).args(order).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())).last() == Some(&true)
}

#[cfg(not(windows))]
fn allow(program: &Path) -> bool {
    let _ = orders(program);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_soloist_is_let_through() {
        let dir = std::env::temp_dir().join(format!("spotidwid-wall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["soloist.exe", "other.exe"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert!(fits(&dir.join("soloist.exe")));
        assert!(!fits(&dir.join("other.exe")) && !fits(Path::new("soloist.exe")) && !fits(&dir.join("gone").join("soloist.exe")));
        let [forget, allow] = orders(&dir.join("soloist.exe"));
        assert!(forget.contains(&"delete".to_string()) && allow.contains(&"remoteip=localsubnet".to_string()));
        assert!([forget, allow].iter().all(|order| order.iter().any(|word| word.starts_with("program=") && word.ends_with("soloist.exe"))));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
