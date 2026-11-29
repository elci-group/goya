//! Process-local building blocks for Intel GPU launch plans.
//!
//! [`LevelZeroLaunchPlan`] performs the checked arithmetic for a bounded
//! Level Zero kernel launch. This type plans the launch; it never compiles
//! kernels, contacts a driver, or executes work on a GPU.

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LevelZeroError {
    ZeroWorkgroupSize,
    WorkgroupSizeNotPowerOfTwo,
    WorkgroupSizeTooLarge,
    ZeroWorkgroups,
    WorkgroupsTooLarge,
    ZeroSlmBytes,
    SlmBytesTooLarge,
    ThreadCountOverflow,
}

impl fmt::Display for LevelZeroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroWorkgroupSize => "workgroup size must be positive",
            Self::WorkgroupSizeNotPowerOfTwo => "workgroup size must be a power of two",
            Self::WorkgroupSizeTooLarge => "workgroup size exceeds the Level Zero limit of 1024",
            Self::ZeroWorkgroups => "workgroup count must be positive",
            Self::WorkgroupsTooLarge => "workgroup count exceeds the supported bound",
            Self::ZeroSlmBytes => "shared local memory bound must be positive",
            Self::SlmBytesTooLarge => "shared local memory bound exceeds the supported bound",
            Self::ThreadCountOverflow => "total thread count does not fit the supported bound",
        })
    }
}

impl std::error::Error for LevelZeroError {}

/// Level Zero limit: at most 1024 threads per workgroup on every
/// architecture in the catalog.
pub const MAX_WORKGROUP_SIZE: u32 = 1024;
/// Deliberately bounded below the hardware grid limit; the plan type stays
/// within a conservative dispatch envelope.
pub const MAX_WORKGROUPS: u32 = 1_000_000;
/// Per-workgroup shared local memory bound (64 KiB). The plan bound is the
/// conservative minimum across the catalog, not the largest any
/// architecture supports.
pub const MAX_SLM_BYTES: u64 = 65_536;

/// Checked launch arithmetic for one bounded Level Zero kernel launch.
/// This type plans the launch; it never executes work on a GPU.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LevelZeroLaunchPlan {
    workgroup_size: u32,
    workgroups: u32,
    max_slm_bytes: u64,
}

impl LevelZeroLaunchPlan {
    pub fn new(
        workgroup_size: u32,
        workgroups: u32,
        max_slm_bytes: u64,
    ) -> Result<Self, LevelZeroError> {
        if workgroup_size == 0 {
            return Err(LevelZeroError::ZeroWorkgroupSize);
        }
        if !workgroup_size.is_power_of_two() {
            return Err(LevelZeroError::WorkgroupSizeNotPowerOfTwo);
        }
        if workgroup_size > MAX_WORKGROUP_SIZE {
            return Err(LevelZeroError::WorkgroupSizeTooLarge);
        }
        if workgroups == 0 {
            return Err(LevelZeroError::ZeroWorkgroups);
        }
        if workgroups > MAX_WORKGROUPS {
            return Err(LevelZeroError::WorkgroupsTooLarge);
        }
        if max_slm_bytes == 0 {
            return Err(LevelZeroError::ZeroSlmBytes);
        }
        if max_slm_bytes > MAX_SLM_BYTES {
            return Err(LevelZeroError::SlmBytesTooLarge);
        }
        if u64::from(workgroups) * u64::from(workgroup_size) > u64::from(u32::MAX) {
            return Err(LevelZeroError::ThreadCountOverflow);
        }
        Ok(Self {
            workgroup_size,
            workgroups,
            max_slm_bytes,
        })
    }

    pub fn workgroup_size(&self) -> u32 {
        self.workgroup_size
    }

    pub fn workgroups(&self) -> u32 {
        self.workgroups
    }

    pub fn max_slm_bytes(&self) -> u64 {
        self.max_slm_bytes
    }

    /// Total threads across the planned grid.
    pub fn total_threads(&self) -> u64 {
        u64::from(self.workgroups) * u64::from(self.workgroup_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_accepts_full_bounds_and_rejects_violations() {
        let plan =
            LevelZeroLaunchPlan::new(MAX_WORKGROUP_SIZE, MAX_WORKGROUPS, MAX_SLM_BYTES).unwrap();
        assert_eq!(plan.workgroup_size(), MAX_WORKGROUP_SIZE);
        assert_eq!(
            plan.total_threads(),
            u64::from(MAX_WORKGROUPS) * u64::from(MAX_WORKGROUP_SIZE)
        );
        assert_eq!(
            LevelZeroLaunchPlan::new(0, 1, 1024),
            Err(LevelZeroError::ZeroWorkgroupSize)
        );
        assert_eq!(
            LevelZeroLaunchPlan::new(63, 1, 1024),
            Err(LevelZeroError::WorkgroupSizeNotPowerOfTwo)
        );
        assert_eq!(
            LevelZeroLaunchPlan::new(MAX_WORKGROUP_SIZE * 2, 1, 1024),
            Err(LevelZeroError::WorkgroupSizeTooLarge)
        );
        assert_eq!(
            LevelZeroLaunchPlan::new(1, 0, 1024),
            Err(LevelZeroError::ZeroWorkgroups)
        );
        assert_eq!(
            LevelZeroLaunchPlan::new(1, MAX_WORKGROUPS + 1, 1024),
            Err(LevelZeroError::WorkgroupsTooLarge)
        );
        assert_eq!(
            LevelZeroLaunchPlan::new(1, 1, 0),
            Err(LevelZeroError::ZeroSlmBytes)
        );
        assert_eq!(
            LevelZeroLaunchPlan::new(1, 1, MAX_SLM_BYTES + 1),
            Err(LevelZeroError::SlmBytesTooLarge)
        );
    }
}
