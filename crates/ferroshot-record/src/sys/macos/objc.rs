//! Small helpers around the Objective-C runtime.

use crate::{RecordError, Result};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_core_foundation::CFString;
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSString};
use std::sync::mpsc;
use std::time::Duration;

/// A reference that is handed to another thread.
///
/// Only used for Core Foundation and Objective-C objects that Apple documents as thread-safe
/// (buffers, run loops, devices) or that are used by one thread at a time (writer, stream).
pub struct SendRef<T>(pub T);

impl<T> SendRef<T> {
    /// Taking the whole wrapper keeps closures from capturing only the field.
    pub fn into_inner(self) -> T {
        self.0
    }
}

// SAFETY: see the type's documentation.
unsafe impl<T> Send for SendRef<T> {}

/// Threads made by Rust have no autorelease pool, so temporaries would pile up without this.
pub fn autoreleased<T>(work: impl FnOnce() -> T) -> T {
    autoreleasepool(|_| work())
}

pub fn backend(what: &str) -> RecordError {
    RecordError::Backend(what.into())
}

pub fn ns_error(what: &str, error: &NSError) -> RecordError {
    RecordError::Backend(format!("{what}: {}", error.localizedDescription()))
}

/// Keys of the Core Video and Core Media dictionaries are toll-free bridged to `NSString`.
pub fn bridged(key: &CFString) -> &NSString {
    // SAFETY: `CFString` and `NSString` are toll-free bridged.
    unsafe { &*std::ptr::from_ref(key).cast::<NSString>() }
}

pub type Settings = Retained<NSDictionary<NSString, AnyObject>>;

pub fn dictionary(entries: &[(&NSString, &AnyObject)]) -> Settings {
    let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) = entries.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}

pub fn number(value: i64) -> Retained<NSNumber> {
    NSNumber::new_i64(value)
}

pub fn flag(value: bool) -> Retained<NSNumber> {
    NSNumber::new_bool(value)
}

/// Waits for the value a completion handler sends.
pub fn wait<T>(receiver: &mpsc::Receiver<T>, what: &str) -> Result<T> {
    // Generous: the first call can sit behind a permission dialog.
    receiver
        .recv_timeout(Duration::from_secs(60))
        .map_err(|_| backend(&format!("{what} did not answer")))
}
