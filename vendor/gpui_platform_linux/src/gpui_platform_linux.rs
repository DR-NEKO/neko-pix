#![cfg(any(target_os = "linux", target_os = "freebsd"))]
// NekoPix modification: optional X11 popup first-frame hook.
mod linux;
#[cfg(feature = "x11")]
mod initial_popup;
#[cfg(feature = "x11")]
pub use initial_popup::{PopupFrame, initial_popup_frame};

pub use linux::{current_platform, linux_platform};
