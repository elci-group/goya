//! Process-local relay state machine for declared direct-tune requests.
//!
//! The relay bounds, serializes and records tune requests. It never calls a
//! platform tuner, never verifies that a channel actually changed, and cannot
//! preempt or replace the platform's own tuning state: the host bridge or
//! peer service that receives a dispatched request performs the privileged
//! work. A denial is a recorded outcome, never a fallback to a direct
//! privileged call.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Mutex, MutexGuard};

/// Maximum tune requests held in the pending queue at any moment.
pub const MAX_PENDING_REQUESTS: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuneMode {
    Watch,
    Preview,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuningRelayError {
    ZeroChannel,
    ChannelExceedsBound,
    PreviewOnly,
    QueueFull,
    DispatchInFlight,
    NothingDispatched,
    Poisoned,
}

impl fmt::Display for TuningRelayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroChannel => "channel number must be positive",
            Self::ChannelExceedsBound => "channel number exceeds the supported 9999 bound",
            Self::PreviewOnly => "declaration permits preview tunes only",
            Self::QueueFull => "pending tune queue is full",
            Self::DispatchInFlight => "a tune request is already in flight",
            Self::NothingDispatched => "no tune request is in flight",
            Self::Poisoned => "relay lock was poisoned",
        })
    }
}

impl std::error::Error for TuningRelayError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TuneRequest {
    pub sequence: u64,
    pub channel: u16,
    pub mode: TuneMode,
}

/// A process-local relay for one declared channel. Requests are queued FIFO,
/// dispatched one at a time, and settled explicitly by the caller that owns
/// the host bridge interaction.
pub struct TuningRelay {
    channel: u16,
    preview_only: bool,
    next_sequence: Mutex<u64>,
    pending: Mutex<VecDeque<TuneRequest>>,
    in_flight: Mutex<Option<TuneRequest>>,
    acknowledged_count: Mutex<u32>,
    denied_count: Mutex<u32>,
}

fn lock<T>(value: &Mutex<T>) -> Result<MutexGuard<'_, T>, TuningRelayError> {
    value.lock().map_err(|_| TuningRelayError::Poisoned)
}

impl TuningRelay {
    pub fn new(channel: u16, preview_only: bool) -> Result<Self, TuningRelayError> {
        if channel == 0 {
            return Err(TuningRelayError::ZeroChannel);
        }
        if channel > 9999 {
            return Err(TuningRelayError::ChannelExceedsBound);
        }
        Ok(Self {
            channel,
            preview_only,
            next_sequence: Mutex::new(0),
            pending: Mutex::new(VecDeque::new()),
            in_flight: Mutex::new(None),
            acknowledged_count: Mutex::new(0),
            denied_count: Mutex::new(0),
        })
    }

    pub fn declared_channel(&self) -> u16 {
        self.channel
    }

    pub fn is_preview_only(&self) -> bool {
        self.preview_only
    }

    /// Queue one tune request and return its sequence number.
    pub fn request(&self, mode: TuneMode) -> Result<u64, TuningRelayError> {
        if self.preview_only && mode == TuneMode::Watch {
            return Err(TuningRelayError::PreviewOnly);
        }
        let mut pending = lock(&self.pending)?;
        if pending.len() == MAX_PENDING_REQUESTS {
            return Err(TuningRelayError::QueueFull);
        }
        let mut next_sequence = lock(&self.next_sequence)?;
        let sequence = *next_sequence;
        *next_sequence = next_sequence
            .checked_add(1)
            .ok_or(TuningRelayError::QueueFull)?;
        pending.push_back(TuneRequest {
            sequence,
            channel: self.channel,
            mode,
        });
        Ok(sequence)
    }

    /// Move the oldest pending request into flight. Returns `Ok(None)` when
    /// the queue is empty; at most one request is ever in flight.
    pub fn dispatch_next(&self) -> Result<Option<TuneRequest>, TuningRelayError> {
        let mut in_flight = lock(&self.in_flight)?;
        if in_flight.is_some() {
            return Err(TuningRelayError::DispatchInFlight);
        }
        let mut pending = lock(&self.pending)?;
        match pending.pop_front() {
            Some(request) => {
                *in_flight = Some(request);
                Ok(Some(request))
            }
            None => Ok(None),
        }
    }

    /// Settle the in-flight request as acknowledged by the relay facility.
    pub fn acknowledge(&self) -> Result<(), TuningRelayError> {
        let mut in_flight = lock(&self.in_flight)?;
        if in_flight.take().is_none() {
            return Err(TuningRelayError::NothingDispatched);
        }
        drop(in_flight);
        let mut acknowledged = lock(&self.acknowledged_count)?;
        *acknowledged = acknowledged
            .checked_add(1)
            .ok_or(TuningRelayError::Poisoned)?;
        Ok(())
    }

    /// Settle the in-flight request as denied. The denial is recorded; the
    /// relay never retries by issuing a direct privileged call.
    pub fn deny(&self) -> Result<(), TuningRelayError> {
        let mut in_flight = lock(&self.in_flight)?;
        if in_flight.take().is_none() {
            return Err(TuningRelayError::NothingDispatched);
        }
        drop(in_flight);
        let mut denied = lock(&self.denied_count)?;
        *denied = denied.checked_add(1).ok_or(TuningRelayError::Poisoned)?;
        Ok(())
    }

    pub fn pending_count(&self) -> Result<usize, TuningRelayError> {
        Ok(lock(&self.pending)?.len())
    }

    pub fn in_flight(&self) -> Result<Option<TuneRequest>, TuningRelayError> {
        Ok(*lock(&self.in_flight)?)
    }

    pub fn acknowledged_count(&self) -> Result<u32, TuningRelayError> {
        Ok(*lock(&self.acknowledged_count)?)
    }

    pub fn denied_count(&self) -> Result<u32, TuningRelayError> {
        Ok(*lock(&self.denied_count)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_enforces_channel_bounds() {
        assert_eq!(
            TuningRelay::new(0, false).map(|_| ()).unwrap_err(),
            TuningRelayError::ZeroChannel
        );
        assert_eq!(
            TuningRelay::new(10_000, false).map(|_| ()).unwrap_err(),
            TuningRelayError::ChannelExceedsBound
        );
        let relay = TuningRelay::new(7, true).unwrap();
        assert_eq!(relay.declared_channel(), 7);
        assert!(relay.is_preview_only());
    }

    #[test]
    fn sequences_are_fifo_and_bounded() {
        let relay = TuningRelay::new(5, false).unwrap();
        for expected in 0..MAX_PENDING_REQUESTS as u64 {
            assert_eq!(relay.request(TuneMode::Watch).unwrap(), expected);
        }
        assert_eq!(
            relay.request(TuneMode::Preview),
            Err(TuningRelayError::QueueFull)
        );
        assert_eq!(relay.pending_count().unwrap(), MAX_PENDING_REQUESTS);
        for expected in 0..MAX_PENDING_REQUESTS as u64 {
            let dispatched = relay.dispatch_next().unwrap().unwrap();
            assert_eq!(dispatched.sequence, expected);
            assert_eq!(dispatched.channel, 5);
            relay.acknowledge().unwrap();
        }
        assert_eq!(relay.dispatch_next().unwrap(), None);
        assert_eq!(
            relay.acknowledged_count().unwrap(),
            MAX_PENDING_REQUESTS as u32
        );
    }

    #[test]
    fn only_one_request_is_in_flight_at_a_time() {
        let relay = TuningRelay::new(3, false).unwrap();
        assert_eq!(
            relay.acknowledge(),
            Err(TuningRelayError::NothingDispatched)
        );
        relay.request(TuneMode::Watch).unwrap();
        assert!(relay.dispatch_next().unwrap().is_some());
        assert_eq!(
            relay.dispatch_next(),
            Err(TuningRelayError::DispatchInFlight)
        );
        relay.acknowledge().unwrap();
        assert_eq!(relay.in_flight().unwrap(), None);
    }

    #[test]
    fn preview_only_declaration_rejects_watch_tunes() {
        let relay = TuningRelay::new(2, true).unwrap();
        assert_eq!(
            relay.request(TuneMode::Watch),
            Err(TuningRelayError::PreviewOnly)
        );
        assert!(relay.request(TuneMode::Preview).is_ok());
    }

    #[test]
    fn denials_are_counted_and_never_retried_directly() {
        let relay = TuningRelay::new(9, false).unwrap();
        relay.request(TuneMode::Watch).unwrap();
        relay.dispatch_next().unwrap().unwrap();
        relay.deny().unwrap();
        assert_eq!(relay.deny(), Err(TuningRelayError::NothingDispatched));
        assert_eq!(relay.denied_count().unwrap(), 1);
        assert_eq!(relay.acknowledged_count().unwrap(), 0);
        assert_eq!(relay.in_flight().unwrap(), None);
    }
}
