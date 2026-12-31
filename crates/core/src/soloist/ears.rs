//! Lets the visualisers and the waveform hear what Soloist plays.
//!
//! Soloist gives no sound to anybody, but Windows can hand on what one program
//! plays ("process loopback", from Windows 10 2004 on), and so can a Mac
//! ([`mac`]). Only Soloist's own
//! sound is taken, only while it plays, and none of it is kept. It changes
//! nothing about what is heard: if it doesn't work, the music goes on, and the
//! visualisers rest. How it's done follows Spotifast (MIT, see THIRD_PARTY.md).
use crate::analysis::Analyzer;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

#[cfg(target_os = "macos")]
mod mac;

pub struct Ears {
    shared: Arc<Shared>,
    #[cfg(any(windows, target_os = "macos"))]
    thread: Option<std::thread::Thread>,
}

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
struct Shared {
    analyzer: Arc<Analyzer>,
    /// It listens, or could at once.
    audible: Arc<AtomicBool>,
    listen: AtomicBool,
    closed: AtomicBool,
    percent: AtomicU32,
}

/// How much Soloist turns its sound down at a volume: half a dB for each
/// percent, and the last ten straight to nothing.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn gain(percent: u32) -> f64 {
    let percent = f64::from(percent.min(100));
    if percent >= 10.0 {
        10f64.powf((percent - 100.0) / 40.0)
    } else {
        percent / 10.0 * 10f64.powf(-90.0 / 40.0)
    }
}

/// Somebody asked for it to be tried anew.
static ANEW: AtomicBool = AtomicBool::new(false);

/// Lets macOS ask once more whether Spotidwid may hear Soloist, whatever was
/// answered before: that answer may have been a no, or given to another version.
pub fn ask_again() {
    #[cfg(target_os = "macos")]
    match std::process::Command::new("/usr/bin/tccutil").args(["reset", "AudioCapture", "com.dwidar.spotidwid"]).output() {
        Ok(done) if done.status.success() => {}
        Ok(done) => log::warn!("the old answer stays: {}", String::from_utf8_lossy(&done.stderr).trim()),
        Err(e) => log::warn!("the old answer stays: {e}"),
    }
    ANEW.store(true, Relaxed);
}

impl Ears {
    pub fn open(program: u32, analyzer: Arc<Analyzer>, audible: Arc<AtomicBool>) -> Self {
        let shared = Arc::new(Shared { analyzer, audible, listen: AtomicBool::new(false), closed: AtomicBool::new(false), percent: AtomicU32::new(100) });
        #[cfg(any(windows, target_os = "macos"))]
        {
            let of = shared.clone();
            let work = move || {
                #[cfg(windows)]
                let ended = windows::listen(program, &of);
                #[cfg(target_os = "macos")]
                let ended = mac::listen(program, &of);
                if let Err(e) = ended {
                    log::warn!("can't hear Soloist, so the visualisers rest: {e}");
                }
                of.audible.store(false, Relaxed);
            };
            let thread = std::thread::Builder::new().name("soloist-ears".into()).spawn(work).ok().map(|t| t.thread().clone());
            Self { shared, thread }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = program;
            Self { shared }
        }
    }

    pub fn volume(&self, percent: u32) {
        self.shared.percent.store(percent, Relaxed);
    }

    /// Soloist plays, or doesn't any more.
    pub fn listen(&self, on: bool) {
        if self.shared.listen.swap(on, Relaxed) != on {
            self.wake();
        }
    }

    fn wake(&self) {
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(thread) = &self.thread {
            thread.unpark();
        }
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        self.shared.closed.store(true, Relaxed);
        self.wake();
    }
}

#[cfg(windows)]
mod windows {
    use super::{gain, Shared};
    use crate::listen::SAMPLE_RATE;
    use std::mem::ManuallyDrop;
    use std::sync::atomic::Ordering::Relaxed;
    use std::sync::mpsc::{channel, Sender};
    use std::time::Duration;
    use windows::core::{implement, Error, IUnknown, Interface, Ref, Result, HRESULT};
    use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, BLOB, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::Win32::System::Variant::VT_BLOB;

    /// More at once than any device hands on.
    const MOST: u32 = SAMPLE_RATE as u32;

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct Opened(Sender<()>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Opened_Impl {
        fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
            let _ = self.0.send(());
            Ok(())
        }
    }

    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }

    struct Ready(HANDLE);
    impl Drop for Ready {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    struct Capture {
        client: IAudioClient,
        packets: IAudioCaptureClient,
        ready: Ready,
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            let _ = unsafe { self.client.Stop() };
        }
    }

    impl Capture {
        /// What `program` and those it started play, in the way the analyzer takes it.
        fn open(program: u32) -> Result<Self> {
            let mut about = AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: program, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE },
                },
            };
            // It only points at `about`: never cleared, which would free that.
            let blob = BLOB { cbSize: size_of_val(&about) as u32, pBlobData: (&raw mut about).cast() };
            let about = ManuallyDrop::new(PROPVARIANT {
                Anonymous: PROPVARIANT_0 { Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 { vt: VT_BLOB, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { blob } }) },
            });
            let (say, opened) = channel();
            let handler: IActivateAudioInterfaceCompletionHandler = Opened(say).into();
            unsafe {
                let asked = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*about), &handler)?;
                // `about` has to stay until then, so there's no giving up earlier.
                opened.recv_timeout(Duration::from_secs(10)).map_err(|_| Error::new(E_FAIL, "it didn't open in time"))?;
                let (mut went, mut found) = (HRESULT(0), None::<IUnknown>);
                asked.GetActivateResult(&mut went, &mut found)?;
                went.ok()?;
                let client: IAudioClient = found.ok_or_else(|| Error::from(E_FAIL))?.cast()?;
                let frame = 2 * size_of::<f32>() as u16;
                let format = WAVEFORMATEX {
                    wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
                    nChannels: 2,
                    nSamplesPerSec: SAMPLE_RATE as u32,
                    nAvgBytesPerSec: SAMPLE_RATE as u32 * u32::from(frame),
                    nBlockAlign: frame,
                    wBitsPerSample: 32,
                    cbSize: 0,
                };
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 0, 0, &format, None)?;
                let packets = client.GetService()?;
                let ready = Ready(CreateEventW(None, false, false, None)?);
                client.SetEventHandle(ready.0)?;
                Ok(Self { client, packets, ready })
            }
        }

        /// Gives everything that's there to `take`.
        fn empty(&self, mut take: impl FnMut(&[f32])) -> Result<()> {
            unsafe {
                while self.packets.GetNextPacketSize()? > 0 {
                    let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                    self.packets.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    // A silent one still says how long it is.
                    if frames <= MOST && !data.is_null() && flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                        take(std::slice::from_raw_parts(data.cast::<f32>(), frames as usize * 2));
                    }
                    self.packets.ReleaseBuffer(frames)?;
                }
            }
            Ok(())
        }
    }

    /// Listens until it's closed or fails.
    pub fn listen(program: u32, shared: &Shared) -> Result<()> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        let _com = Com;
        let capture = Capture::open(program)?;
        log::info!("the visualisers hear Soloist");
        shared.audible.store(true, Relaxed);
        let mut frames: Vec<[f32; 2]> = Vec::new();
        while !shared.closed.load(Relaxed) {
            if !shared.listen.load(Relaxed) {
                std::thread::park();
                continue;
            }
            unsafe { capture.client.Start()? };
            while shared.listen.load(Relaxed) && !shared.closed.load(Relaxed) {
                unsafe { WaitForSingleObject(capture.ready.0, 100) };
                let gain = gain(shared.percent.load(Relaxed)) as f32;
                capture.empty(|heard| {
                    frames.clear();
                    frames.extend(heard.as_chunks::<2>().0.iter().map(|frame| frame.map(|s| if gain > 0.0 && s.is_finite() { s / gain } else { 0.0 })));
                    shared.analyzer.push_live(&frames);
                })?;
            }
            // Not reset: on some Windows it stays silent after that. What's left is old.
            unsafe { capture.client.Stop()? };
            capture.empty(|_| {})?;
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Windows lets a program listen to another one, though there's nothing to hear here.
        #[test]
        fn windows_lets_it_listen() {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
            let _com = Com;
            let capture = Capture::open(std::process::id()).unwrap();
            unsafe { capture.client.Start().unwrap() };
            std::thread::sleep(Duration::from_millis(100));
            capture.empty(|heard| assert!(heard.iter().all(|s| s.is_finite()))).unwrap();
            unsafe { capture.client.Stop().unwrap() };
            capture.empty(|_| {}).unwrap();
            unsafe { capture.client.Start().unwrap() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_volume_is_undone() {
        for (percent, db) in [(100, 0.0), (72, -14.0), (40, -30.0), (10, -45.0), (5, -51.02), (1, -65.0)] {
            assert!((20.0 * gain(percent).log10() - db).abs() < 0.05, "{percent}");
        }
        assert_eq!(gain(0), 0.0);
    }
}
