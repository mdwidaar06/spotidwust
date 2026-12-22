//! What Spotidwid uses of the computer, for the line in Settings. It is only
//! asked while that shows.
use std::time::{Duration, Instant};

/// The processor time that all of the program's threads took so far, and the
/// memory that is its own.
#[cfg(windows)]
fn used() -> Option<(Duration, u64)> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut times = [FILETIME::default(); 4];
    let [born, died, kernel, user] = &mut times;
    let mut memory = PROCESS_MEMORY_COUNTERS_EX2::default();
    // SAFETY: plain queries about this program; what they fill in lives through the calls, and has the size they are told.
    let own = unsafe {
        let me = GetCurrentProcess();
        GetProcessTimes(me, born, died, kernel, user).ok()?;
        // The Task Manager's number, which older versions of Windows 10 don't tell.
        if K32GetProcessMemoryInfo(me, (&raw mut memory).cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32).as_bool() {
            memory.PrivateWorkingSetSize
        } else if K32GetProcessMemoryInfo(me, (&raw mut memory).cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).as_bool() {
            memory.PrivateUsage
        } else {
            return None;
        }
    };
    // In steps of 100 ns.
    let time = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) * 100;
    Some((Duration::from_nanos(time(times[2]) + time(times[3])), own as u64))
}

#[cfg(unix)]
fn used() -> Option<(Duration, u64)> {
    #[repr(C)]
    struct Time {
        seconds: std::ffi::c_long,
        nanos: std::ffi::c_long,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, time: *mut Time) -> i32;
    }
    /// The clock that runs with this program's processor time.
    const OF_PROCESS: i32 = if cfg!(target_os = "macos") { 12 } else { 2 };
    let mut time = Time { seconds: 0, nanos: 0 };
    // SAFETY: a plain query that fills in `time`.
    let known = unsafe { clock_gettime(OF_PROCESS, &mut time) } == 0;
    known.then(|| Duration::new(time.seconds as u64, time.nanos as u32)).zip(own_memory())
}

/// The Activity Monitor's number.
#[cfg(target_os = "macos")]
fn own_memory() -> Option<u64> {
    /// The first form of `rusage_info`.
    #[repr(C)]
    #[derive(Default)]
    struct Info {
        id: [u8; 16],
        times: [u64; 2],
        wakeups: [u64; 2],
        page_ins: u64,
        wired: u64,
        resident: u64,
        footprint: u64,
        lifetime: [u64; 2],
    }
    unsafe extern "C" {
        fn proc_pid_rusage(process: i32, form: i32, info: *mut Info) -> i32;
    }
    let mut info = Info::default();
    // SAFETY: a plain query about this program, which fills in the form asked for.
    let known = unsafe { proc_pid_rusage(std::process::id() as i32, 0, &mut info) } == 0;
    known.then_some(info.footprint)
}

/// What is in memory now and not shared with other programs, in pages.
#[cfg(all(unix, not(target_os = "macos")))]
fn own_memory() -> Option<u64> {
    let pages = std::fs::read_to_string("/proc/self/statm").ok()?;
    let mut pages = pages.split(' ').skip(1).map_while(|n| n.parse::<u64>().ok());
    Some((pages.next()? - pages.next()?) * 4096)
}

/// What it used lately.
#[derive(Default)]
pub struct Usage {
    last: Option<(Instant, Duration)>,
    now: Option<(f32, u64)>,
}

impl Usage {
    /// How often it's worth a look.
    pub const EVERY: Duration = Duration::from_secs(2);

    /// Looks again. The processor's share is that of the time since the last
    /// look, so there is none the first time, or after a while without one.
    pub fn look(&mut self) {
        let now = Instant::now();
        let Some((busy, memory)) = used() else { return };
        let last = self.last.replace((now, busy)).filter(|(at, _)| now - *at < 3 * Self::EVERY);
        let cores = std::thread::available_parallelism().map_or(1.0, |n| n.get() as f32);
        self.now = last.map(|(at, before)| {
            let share = busy.saturating_sub(before).as_secs_f32() / (now - at).as_secs_f32().max(0.001) / cores;
            (share.min(1.0), memory)
        });
    }

    /// In words, once it's known.
    pub fn words(&self) -> String {
        match self.now {
            Some((share, memory)) => format!("{:.1}% of the processor, {:.0} MB of memory", share * 100.0, memory as f64 / 1_048_576.0),
            None => "Having a look…".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_what_the_program_uses() {
        let mut usage = Usage::default();
        usage.look();
        assert_eq!(usage.now, None);
        // Some work and some memory to notice.
        let held = std::hint::black_box(vec![1u8; 32 << 20]);
        let from = Instant::now();
        while from.elapsed() < Duration::from_millis(60) {}
        usage.look();
        let (share, memory) = usage.now.unwrap();
        assert!(share > 0.0 && share <= 1.0, "{share}");
        assert!(memory >= held.len() as u64 && memory < 4 << 30, "{memory}");
        assert!(usage.words().ends_with("MB of memory"));
    }
}
