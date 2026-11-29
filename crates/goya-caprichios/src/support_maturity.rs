//! Descriptive maturity labels for capability implementations.
//!
//! A maturity value records the strength of the implementation and evidence
//! available to a caller. It does not probe hardware, load a runtime, or prove
//! that a capability is available on the current host.

use core::fmt;

/// The highest demonstrated implementation stage for a capability.
///
/// These stages describe library artifacts and test evidence. In particular,
/// [`CapabilityMaturity::PlatformQualified`] is a claim that platform-specific
/// qualification evidence exists; this enum never gathers or verifies that
/// evidence itself.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum CapabilityMaturity {
    /// A catalog proposal or contract sketch without an implementation.
    Draft,
    /// A deterministic plan or generated artifact exists, but no operation is
    /// executed by the library.
    PlanOnly,
    /// The library executes a process-local implementation, without requiring
    /// a device or external platform service.
    ProcessLocal,
    /// A controlled integration path has been exercised against a specific
    /// runtime or test environment.
    ControlledIntegration,
    /// The capability has been exercised and qualified on a named platform
    /// configuration with recorded evidence.
    PlatformQualified,
}

impl CapabilityMaturity {
    /// Stable, machine-readable spelling for reports and serialized metadata.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::PlanOnly => "plan_only",
            Self::ProcessLocal => "process_local",
            Self::ControlledIntegration => "controlled_integration",
            Self::PlatformQualified => "platform_qualified",
        }
    }

    /// Whether the described stage includes execution of an operation.
    ///
    /// This describes the implementation stage, not whether execution is
    /// available or appropriate on the current machine.
    pub const fn includes_execution(self) -> bool {
        matches!(
            self,
            Self::ProcessLocal | Self::ControlledIntegration | Self::PlatformQualified
        )
    }

    /// Whether platform-specific qualification evidence is part of this stage.
    ///
    /// The result is only a property of the label. It does not validate that
    /// any evidence was actually collected.
    pub const fn requires_platform_evidence(self) -> bool {
        matches!(self, Self::PlatformQualified)
    }
}

impl fmt::Display for CapabilityMaturity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::CapabilityMaturity;

    #[test]
    fn stable_labels_are_unique_and_machine_readable() {
        let labels = [
            CapabilityMaturity::Draft.as_str(),
            CapabilityMaturity::PlanOnly.as_str(),
            CapabilityMaturity::ProcessLocal.as_str(),
            CapabilityMaturity::ControlledIntegration.as_str(),
            CapabilityMaturity::PlatformQualified.as_str(),
        ];
        for (index, label) in labels.iter().enumerate() {
            assert!(label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_'));
            assert!(!labels[..index].contains(label));
        }
    }

    #[test]
    fn execution_and_platform_evidence_are_distinct_claims() {
        assert!(!CapabilityMaturity::Draft.includes_execution());
        assert!(!CapabilityMaturity::PlanOnly.includes_execution());
        assert!(CapabilityMaturity::ProcessLocal.includes_execution());
        assert!(CapabilityMaturity::ControlledIntegration.includes_execution());
        assert!(CapabilityMaturity::PlatformQualified.includes_execution());

        assert!(!CapabilityMaturity::ControlledIntegration.requires_platform_evidence());
        assert!(CapabilityMaturity::PlatformQualified.requires_platform_evidence());
    }

    #[test]
    fn display_uses_the_stable_label() {
        assert_eq!(
            CapabilityMaturity::PlatformQualified.to_string(),
            "platform_qualified"
        );
    }
}
