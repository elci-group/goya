//! Declarative direct TV tuning that fails closed on unreported relay facilities.
//!
//! The direct tuning issue: an application scene cannot tune a TV tuner by
//! calling the platform's tuner service directly. That service is privileged
//! and denies calls from the application jail, so a hard-coded direct tune
//! request fails at runtime with no negotiated alternative and no diagnostic.
//! This recipe makes tuning a typed capability instead: a declaration
//! normalizes into canonical IR, and lowering succeeds only when the host
//! reports an explicit tuning relay facility (a privileged peer service or
//! platform bridge). The lowered artifact never emits a direct privileged
//! call; it constructs a process-local relay that bounds and serializes tune
//! requests through the reported facility.

use std::fmt;

pub const CONTRACT: &str = "goya.media.tuning.peer_relay.v1";
pub const RECIPE_VERSION: &str = "0.0.1";
pub const MAX_CHANNEL_NUMBER: u16 = 9999;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirectTuningDeclaration {
    /// Positive virtual channel number within [`MAX_CHANNEL_NUMBER`].
    pub channel: u16,
    /// When true, only silent preview tunes are permitted; a watch tune is
    /// rejected by the runtime instead of being sent to the relay facility.
    pub preview_only: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirectTuningIr {
    channel: u16,
    preview_only: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    ProcessLocalRust,
    CrossProcess,
    Browser,
    Node,
}

/// Facilities used by the relay object. The relay performs no privileged
/// work itself; `tuning_relay` records that the host reported a facility
/// willing to receive dispatched tune requests.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RuntimeCapabilities {
    pub process_local_memory: bool,
    pub monotonic_clock: bool,
    pub tuning_relay: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Diagnostic {
    ZeroChannel,
    ChannelExceedsBound,
    UnsupportedTarget,
    MissingProcessLocalMemory,
    MissingMonotonicClock,
    MissingTuningRelay,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroChannel => "channel number must be positive",
            Self::ChannelExceedsBound => "channel number exceeds the supported 9999 bound",
            Self::UnsupportedTarget => {
                "direct tuning relay supports only a process-local Rust target"
            }
            Self::MissingProcessLocalMemory => "target runtime must provide process-local memory",
            Self::MissingMonotonicClock => "target runtime must provide a monotonic clock",
            Self::MissingTuningRelay => {
                "host must report a tuning relay facility; direct privileged calls are never emitted"
            }
        })
    }
}

impl std::error::Error for Diagnostic {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectTuningArtifact {
    pub contract: &'static str,
    pub recipe_version: &'static str,
    pub canonical_ir: String,
    pub source: String,
}

impl DirectTuningDeclaration {
    pub fn normalize(self) -> Result<DirectTuningIr, Diagnostic> {
        if self.channel == 0 {
            return Err(Diagnostic::ZeroChannel);
        }
        if self.channel > MAX_CHANNEL_NUMBER {
            return Err(Diagnostic::ChannelExceedsBound);
        }
        Ok(DirectTuningIr {
            channel: self.channel,
            preview_only: self.preview_only,
        })
    }
}

impl DirectTuningIr {
    pub fn channel(&self) -> u16 {
        self.channel
    }

    pub fn preview_only(&self) -> bool {
        self.preview_only
    }

    pub fn canonical(&self) -> String {
        format!(
            "contract={CONTRACT}\nrecipe_version={RECIPE_VERSION}\ntarget=process_local_rust\nchannel={}\nmode={}\
             \npath=reported_relay\ndirect_privileged_call=never\n",
            self.channel,
            if self.preview_only { "preview" } else { "watch" }
        )
    }

    pub fn lower_checked(
        &self,
        target: Target,
        capabilities: RuntimeCapabilities,
    ) -> Result<DirectTuningArtifact, Diagnostic> {
        if target != Target::ProcessLocalRust {
            return Err(Diagnostic::UnsupportedTarget);
        }
        if !capabilities.process_local_memory {
            return Err(Diagnostic::MissingProcessLocalMemory);
        }
        if !capabilities.monotonic_clock {
            return Err(Diagnostic::MissingMonotonicClock);
        }
        if !capabilities.tuning_relay {
            return Err(Diagnostic::MissingTuningRelay);
        }
        Ok(DirectTuningArtifact {
            contract: CONTRACT,
            recipe_version: RECIPE_VERSION,
            canonical_ir: self.canonical(),
            source: format!(
                "// {CONTRACT}; recipe={RECIPE_VERSION}; relay construction only; the host bridge that\n\
                 // receives dispatched requests performs the privileged work.\n\
                 pub fn make_direct_tuning_relay() -> Result<crate::direct_tuning_runtime::TuningRelay, crate::direct_tuning_runtime::TuningRelayError> {{\n    \
                 crate::direct_tuning_runtime::TuningRelay::new({}u16, {})\n}}\n",
                self.channel, self.preview_only
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: RuntimeCapabilities = RuntimeCapabilities {
        process_local_memory: true,
        monotonic_clock: true,
        tuning_relay: true,
    };

    #[test]
    fn declaration_has_deterministic_ir_and_factory_binding() {
        let ir = DirectTuningDeclaration {
            channel: 7,
            preview_only: true,
        }
        .normalize()
        .unwrap();
        assert_eq!(ir.channel(), 7);
        assert!(ir.preview_only());
        let first = ir.lower_checked(Target::ProcessLocalRust, LOCAL).unwrap();
        let second = ir.lower_checked(Target::ProcessLocalRust, LOCAL).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.contract, CONTRACT);
        assert!(first.canonical_ir.contains("channel=7\n"));
        assert!(first.canonical_ir.contains("mode=preview\n"));
        assert!(first.canonical_ir.contains("path=reported_relay\n"));
        assert!(first
            .canonical_ir
            .contains("direct_privileged_call=never\n"));
        assert!(first.source.contains("TuningRelay::new(7u16, true)"));
    }

    #[test]
    fn watch_mode_is_recorded_in_canonical_ir() {
        let ir = DirectTuningDeclaration {
            channel: 4,
            preview_only: false,
        }
        .normalize()
        .unwrap();
        assert!(!ir.preview_only());
        assert!(ir.canonical().contains("mode=watch\n"));
    }

    #[test]
    fn rejects_invalid_channel_numbers() {
        assert_eq!(
            DirectTuningDeclaration {
                channel: 0,
                preview_only: false,
            }
            .normalize(),
            Err(Diagnostic::ZeroChannel)
        );
        assert_eq!(
            DirectTuningDeclaration {
                channel: MAX_CHANNEL_NUMBER + 1,
                preview_only: false,
            }
            .normalize(),
            Err(Diagnostic::ChannelExceedsBound)
        );
    }

    #[test]
    fn negotiation_rejects_unsupported_targets_and_facilities() {
        let ir = DirectTuningDeclaration {
            channel: 1,
            preview_only: false,
        }
        .normalize()
        .unwrap();
        for (target, capabilities, expected) in [
            (Target::Browser, LOCAL, Diagnostic::UnsupportedTarget),
            (
                Target::ProcessLocalRust,
                RuntimeCapabilities {
                    tuning_relay: false,
                    ..LOCAL
                },
                Diagnostic::MissingTuningRelay,
            ),
            (
                Target::ProcessLocalRust,
                RuntimeCapabilities {
                    monotonic_clock: false,
                    ..LOCAL
                },
                Diagnostic::MissingMonotonicClock,
            ),
            (
                Target::ProcessLocalRust,
                RuntimeCapabilities {
                    process_local_memory: false,
                    ..LOCAL
                },
                Diagnostic::MissingProcessLocalMemory,
            ),
        ] {
            assert_eq!(ir.lower_checked(target, capabilities), Err(expected));
        }
        assert_eq!(
            RuntimeCapabilities::default(),
            RuntimeCapabilities {
                process_local_memory: false,
                monotonic_clock: false,
                tuning_relay: false,
            }
        );
    }
}
