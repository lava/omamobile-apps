//! Faults for the tests: errors and races that cannot be had on demand.
//! Only in debug builds; the functions do nothing in a release build.

#[cfg(debug_assertions)]
pub mod knobs {
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64};
    use std::sync::Mutex;

    /// Copying fails with this error number once `FAIL_AFTER` bytes are over.
    pub static FAIL_WITH: AtomicI32 = AtomicI32::new(0);
    pub static FAIL_AFTER: AtomicU64 = AtomicU64::new(0);
    /// Pretends the filesystem knows neither no-replace nor exchange.
    pub static PLAIN_RENAME: AtomicBool = AtomicBool::new(false);
    /// Runs once, right before a finished item is put in its place.
    #[allow(clippy::type_complexity)]
    pub static BEFORE_PUT: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);
}

#[cfg(debug_assertions)]
mod on {
    use super::knobs::*;
    use std::sync::atomic::Ordering::SeqCst;

    pub fn copy_fault(copied: u64) -> std::io::Result<()> {
        match FAIL_WITH.load(SeqCst) {
            0 => Ok(()),
            _ if copied < FAIL_AFTER.load(SeqCst) => Ok(()),
            e => Err(std::io::Error::from_raw_os_error(e)),
        }
    }
    pub fn plain_rename() -> bool {
        PLAIN_RENAME.load(SeqCst)
    }
    pub fn before_put() {
        let f = crate::util::lock(&BEFORE_PUT).take();
        if let Some(f) = f {
            f();
        }
    }
}

#[cfg(not(debug_assertions))]
mod on {
    pub fn copy_fault(_: u64) -> std::io::Result<()> {
        Ok(())
    }
    pub fn plain_rename() -> bool {
        false
    }
    pub fn before_put() {}
}

pub(crate) use on::*;
