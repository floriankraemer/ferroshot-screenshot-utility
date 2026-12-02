//! One backend per operating system, plus a deterministic mock for tests and headless UI work.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub mod mock;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod xcap_screen;

#[cfg(target_os = "linux")]
pub use linux::LinuxBackend as Platform;
#[cfg(target_os = "macos")]
pub use macos::MacBackend as Platform;
#[cfg(target_os = "windows")]
pub use windows::WindowsBackend as Platform;
