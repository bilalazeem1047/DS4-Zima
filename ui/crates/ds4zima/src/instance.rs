//! One DS4 Zima per user session: a second launch asks the first to show its
//! window, then leaves.

const MUTEX: &str = "Local\\DS4Zima.Instance";
const SHOW: &str = "Local\\DS4Zima.Show";

type Handle = *mut core::ffi::c_void;

extern "system" {
    fn CreateMutexW(attributes: *const core::ffi::c_void, owner: i32, name: *const u16) -> Handle;
    fn CreateEventW(attributes: *const core::ffi::c_void, manual: i32, initial: i32, name: *const u16) -> Handle;
    fn SetEvent(event: Handle) -> i32;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    fn GetLastError() -> u32;
}

#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The event later launches set. Its handles stay open until the process ends.
pub struct Instance(usize);

/// None when another instance is running; it has been asked to show itself.
pub fn acquire() -> Option<Instance> {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let (mutex, show) = (wide(MUTEX), wide(SHOW));
    // SAFETY: the names are NUL-terminated; the handles are never closed, so
    // they live as long as the process.
    unsafe {
        CreateMutexW(std::ptr::null(), 0, mutex.as_ptr());
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        let event = CreateEventW(std::ptr::null(), 0, 0, show.as_ptr());
        if first {
            return Some(Instance(event as usize));
        }
        // this launch has the foreground right; hand it over
        AllowSetForegroundWindow(u32::MAX);
        SetEvent(event);
    }
    None
}

impl Instance {
    /// Calls `show` each time another launch asks for the window.
    pub fn listen(self, show: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            const INFINITE: u32 = u32::MAX;
            const WAIT_OBJECT_0: u32 = 0;
            // SAFETY: the event handle is open for the life of the process.
            while unsafe { WaitForSingleObject(self.0 as Handle, INFINITE) } == WAIT_OBJECT_0 {
                show();
            }
        });
    }
}
