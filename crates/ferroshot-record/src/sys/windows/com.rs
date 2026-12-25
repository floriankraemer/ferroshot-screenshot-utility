//! COM and Media Foundation start-up of one thread, and threads that have it.

use super::fail::Context;
use crate::{RecordError, Result};
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFShutdown, MFStartup};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};

/// Keep this alive longer than every COM object of the thread.
pub(super) struct ComGuard;

impl ComGuard {
    pub(super) fn new() -> Result<Self> {
        // SAFETY: plain per-thread initialisation, undone in Drop.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .during("initialise COM")?;
            MFStartup(MF_VERSION, MFSTARTUP_FULL).during("start Media Foundation")?;
        }
        Ok(Self)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: balances the calls in `new` on the same thread.
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

/// Makes window and pointer coordinates of this thread physical pixels.
pub(super) fn use_physical_pixels() {
    // SAFETY: changes a property of the current thread only.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Runs `task` on a new thread with COM, so that the caller's apartment does not matter.
pub(super) fn on_com_thread<T: Send>(task: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let _com = ComGuard::new()?;
                use_physical_pixels();
                task()
            })
            .join()
            .unwrap_or_else(|_| Err(RecordError::Backend("a recording thread panicked".into())))
    })
}
