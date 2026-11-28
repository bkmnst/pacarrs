//! Scoped process activity while playing on macOS.
#[cfg(target_os = "macos")]
mod platform {
    use objc2::{rc::Retained, runtime::ProtocolObject};
    use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, NSString};

    #[derive(Debug, Default)]
    pub(crate) struct GameActivity {
        token: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    }
    impl GameActivity {
        pub fn new() -> Self {
            Self::default()
        }
        pub fn set_active(&mut self, active: bool) {
            if active && self.token.is_none() {
                // UserInteractive includes LatencyCritical. This is an OS
                // activity request, not CPU affinity or a Low Power override.
                self.token = Some(
                    NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                        NSActivityOptions::UserInteractive,
                        &NSString::from_str("Pac-Man Arrangement realtime game and audio"),
                    ),
                );
            } else if !active {
                self.end();
            }
        }
        fn end(&mut self) {
            if let Some(token) = self.token.take() {
                // SAFETY: token is exactly the object returned by beginActivity,
                // retained until this matching endActivity call, exactly once.
                #[allow(unsafe_code)]
                unsafe {
                    NSProcessInfo::processInfo().endActivity(&token);
                }
            }
        }
    }
    impl Drop for GameActivity {
        fn drop(&mut self) {
            self.end();
        }
    }
}
#[cfg(not(target_os = "macos"))]
mod platform {
    #[derive(Debug, Default)]
    pub(crate) struct GameActivity;
    impl GameActivity {
        pub fn new() -> Self {
            Self
        }
        pub fn set_active(&mut self, _: bool) {}
    }
}
pub(crate) use platform::GameActivity;
