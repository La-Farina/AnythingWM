// Both backends share the Linux task name; argv still identifies the backend.
pub fn set_name() {
    #[cfg(target_os = "linux")]
    if let Err(e) = std::fs::write("/proc/self/comm", b"anythingWM") {
        eprintln!("AnythingWM: cannot set process name: {e}");
    }
}
