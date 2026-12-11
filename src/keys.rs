//! Simulated copy/paste keystrokes. macOS uses CoreGraphics events directly (works from any thread);
//! Windows/Linux use `enigo`.

use anyhow::Result;

#[cfg(target_os = "macos")]
mod imp {
    use super::Result;
    use core_foundation::base::TCFType;
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: core_foundation::dictionary::CFDictionaryRef) -> bool;
    }

    const KEY_C: u16 = 8;
    const KEY_V: u16 = 9;

    pub fn is_trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    /// Triggers macOS's "allow TypeWell to control your computer" prompt if not yet trusted.
    pub fn request_trust() -> bool {
        let key = CFString::new("AXTrustedCheckOptionPrompt");
        let dict = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), CFBoolean::true_value().as_CFType())]);
        unsafe { AXIsProcessTrustedWithOptions(dict.as_concrete_TypeRef()) }
    }

    fn send(code: u16) -> Result<()> {
        let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
            .map_err(|_| anyhow::anyhow!("could not create event source"))?;
        for down in [true, false] {
            let ev = CGEvent::new_keyboard_event(source.clone(), code, down)
                .map_err(|_| anyhow::anyhow!("could not create key event"))?;
            ev.set_flags(CGEventFlags::CGEventFlagCommand);
            ev.post(CGEventTapLocation::HID);
        }
        Ok(())
    }

    /// True while the user still holds Control or Option (the hotkey modifiers).
    pub fn modifiers_held() -> bool {
        use core_graphics::event_source::CGEventSourceStateID::CombinedSessionState;
        extern "C" {
            fn CGEventSourceFlagsState(state: i32) -> u64;
        }
        const CONTROL: u64 = 0x0004_0000;
        const OPTION: u64 = 0x0008_0000;
        let _ = CombinedSessionState;
        unsafe { CGEventSourceFlagsState(0) & (CONTROL | OPTION) != 0 } // 0 = combined session state
    }

    pub fn copy() -> Result<()> { send(KEY_C) }
    pub fn paste() -> Result<()> { send(KEY_V) }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::Result;
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};

    pub fn is_trusted() -> bool { true }
    pub fn request_trust() -> bool { true }
    /// We release Ctrl/Alt ourselves before sending the shortcut, so no waiting is needed.
    pub fn modifiers_held() -> bool { false }

    fn chord(letter: char) -> Result<()> {
        let mut e = Enigo::new(&Settings::default()).map_err(|e| anyhow::anyhow!("{e}"))?;
        // The hotkey is Ctrl+Alt+letter and the user may still be holding both: release Alt first.
        let _ = e.key(Key::Alt, Direction::Release);
        e.key(Key::Control, Direction::Press).map_err(|e| anyhow::anyhow!("{e}"))?;
        e.key(Key::Unicode(letter), Direction::Click).map_err(|e| anyhow::anyhow!("{e}"))?;
        e.key(Key::Control, Direction::Release).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(())
    }

    pub fn copy() -> Result<()> { chord('c') }
    pub fn paste() -> Result<()> { chord('v') }
}

pub use imp::{copy, is_trusted, modifiers_held, paste, request_trust};
