//! Process-local building blocks for AMD APU iGPU launch plans.
//!
//! [`HipLaunchPlan`] performs the checked arithmetic for a bounded HIP
//! kernel launch on an integrated Radeon GPU. This type plans the launch;
//! it never compiles kernels, contacts a driver, or executes work on a
//! GPU.

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HipError {
    ZeroWorkgroupSize,
    WorkgroupSizeNotPowerOfTwo,
    WorkgroupSizeTooLarge,
    ZeroWorkgroups,
    WorkgroupsTooLarge,
    ZeroLdsBytes,
    LdsBytesTooLarge,
    ThreadCountOverflow,
}

impl fmt::Display for HipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroWorkgroupSize => "workgroup size must be positive",
            Self::WorkgroupSizeNotPowerOfTwo => "workgroup size must be a power of two",
            Self::WorkgroupSizeTooLarge => "workgroup size exceeds the HIP limit of 1024",
            Self::ZeroWorkgroups => "workgroup count must be positive",
            Self::WorkgroupsTooLarge => "workgroup count exceeds the supported bound",
            Self::ZeroLdsBytes => "local data share bound must be positive",
            Self::LdsBytesTooLarge => "local data share bound exceeds the supported bound",
            Self::ThreadCountOverflow => "total thread count does not fit the supported bound",
        })
    }
}

impl std::error::Error for HipError {}

/// HIP limit: at most 1024 threads per workgroup on every iGPU
/// architecture in the catalog.
pub const MAX_WORKGROUP_SIZE: u32 = 1024;
/// Deliberately bounded below the hardware grid limit; the plan type stays
/// within a conservative dispatch envelope.
pub const MAX_WORKGROUPS: u32 = 1_000_000;
/// Per-workgroup local data share bound (64 KiB). The plan bound is the
/// conservative minimum across the catalog, not the largest any iGPU
/// architecture supports.
pub const MAX_LDS_BYTES: u64 = 65_536;

/// Checked launch arithmetic for one bounded HIP kernel launch on an
/// integrated Radeon GPU. This type plans the launch; it never executes
/// work on a GPU.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HipLaunchPlan {
    workgroup_size: u32,
    workgroups: u32,
    max_lds_bytes: u64,
}

impl HipLaunchPlan {
    pub fn new(workgroup_size: u32, workgroups: u32, max_lds_bytes: u64) -> Result<Self, HipError> {
        if workgroup_size == 0 {
            return Err(HipError::ZeroWorkgroupSize);
        }
        if !workgroup_size.is_power_of_two() {
            return Err(HipError::WorkgroupSizeNotPowerOfTwo);
        }
        if workgroup_size > MAX_WORKGROUP_SIZE {
            return Err(HipError::WorkgroupSizeTooLarge);
        }
        if workgroups == 0 {
            return Err(HipError::ZeroWorkgroups);
        }
        if workgroups > MAX_WORKGROUPS {
            return Err(HipError::WorkgroupsTooLarge);
        }
        if max_lds_bytes == 0 {
            return Err(HipError::ZeroLdsBytes);
        }
        if max_lds_bytes > MAX_LDS_BYTES {
            return Err(HipError::LdsBytesTooLarge);
        }
        if u64::from(workgroups) * u64::from(workgroup_size) > u64::from(u32::MAX) {
            return Err(HipError::ThreadCountOverflow);
        }
        Ok(Self {
            workgroup_size,
            workgroups,
            max_lds_bytes,
        })
    }

    pub fn workgroup_size(&self) -> u32 {
        self.workgroup_size
    }

    pub fn workgroups(&self) -> u32 {
        self.workgroups
    }

    pub fn max_lds_bytes(&self) -> u64 {
        self.max_lds_bytes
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
        let plan = HipLaunchPlan::new(MAX_WORKGROUP_SIZE, MAX_WORKGROUPS, MAX_LDS_BYTES).unwrap();
        assert_eq!(plan.workgroup_size(), MAX_WORKGROUP_SIZE);
        assert_eq!(
            plan.total_threads(),
            u64::from(MAX_WORKGROUPS) * u64::from(MAX_WORKGROUP_SIZE)
        );
        assert_eq!(
            HipLaunchPlan::new(0, 1, 1024),
            Err(HipError::ZeroWorkgroupSize)
        );
        assert_eq!(
            HipLaunchPlan::new(63, 1, 1024),
            Err(HipError::WorkgroupSizeNotPowerOfTwo)
        );
        assert_eq!(
            HipLaunchPlan::new(MAX_WORKGROUP_SIZE * 2, 1, 1024),
            Err(HipError::WorkgroupSizeTooLarge)
        );
        assert_eq!(
            HipLaunchPlan::new(1, 0, 1024),
            Err(HipError::ZeroWorkgroups)
        );
        assert_eq!(
            HipLaunchPlan::new(1, MAX_WORKGROUPS + 1, 1024),
            Err(HipError::WorkgroupsTooLarge)
        );
        assert_eq!(HipLaunchPlan::new(1, 1, 0), Err(HipError::ZeroLdsBytes));
        assert_eq!(
            HipLaunchPlan::new(1, 1, MAX_LDS_BYTES + 1),
            Err(HipError::LdsBytesTooLarge)
        );
    }
}
