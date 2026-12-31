//! Bounds what strangers on the network can make the service do.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const MAX_TRACKED_ADDRESSES: usize = 1024;

/// A number of tasks that may run at the same time.
pub(super) struct Slots {
    used: Arc<AtomicUsize>,
    max: usize,
}

/// One running task. Dropping it frees the slot.
pub(super) struct Slot(Arc<AtomicUsize>);

impl Slots {
    pub(super) fn new(max: usize) -> Self {
        Self {
            used: Arc::default(),
            max,
        }
    }

    pub(super) fn take(&self) -> Option<Slot> {
        let add_one = |used: usize| (used < self.max).then_some(used + 1);
        self.used
            .try_update(Ordering::AcqRel, Ordering::Acquire, add_one)
            .ok()?;
        Some(Slot(Arc::clone(&self.used)))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Lets each address through once per gap.
pub(super) struct RateLimit {
    gap: Duration,
    last_passages: HashMap<IpAddr, Instant>,
}

impl RateLimit {
    pub(super) fn new(gap: Duration) -> Self {
        Self {
            gap,
            last_passages: HashMap::new(),
        }
    }

    pub(super) fn allows(&mut self, address: IpAddr, now: Instant) -> bool {
        let is_recent = |last: &Instant| now.saturating_duration_since(*last) < self.gap;
        if self.last_passages.get(&address).is_some_and(is_recent) {
            return false;
        }
        if self.last_passages.len() >= MAX_TRACKED_ADDRESSES {
            self.last_passages.retain(|_, last| is_recent(last));
        }
        if self.last_passages.len() >= MAX_TRACKED_ADDRESSES {
            return false;
        }
        self.last_passages.insert(address, now);
        true
    }
}

/// Phones are on the local network, so nothing else gets an answer.
pub(super) fn is_local(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => {
            let [first, second, ..] = v4.octets();
            // Private overlays such as Tailscale use 100.64.0.0/10.
            let is_shared = first == 100 && (64..128).contains(&second);
            v4.is_private() || v4.is_link_local() || v4.is_loopback() || is_shared
        }
        IpAddr::V6(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    #[test]
    fn slots_are_freed_when_dropped() {
        let slots = Slots::new(1);
        let first = slots.take();
        assert!(first.is_some() && slots.take().is_none());
        drop(first);
        assert!(slots.take().is_some());
    }

    #[test]
    fn rate_limit_is_per_address_and_bounded() {
        let mut limit = RateLimit::new(Duration::from_secs(1));
        let address = |number: u32| IpAddr::from(Ipv4Addr::from(number));
        let start = Instant::now();
        assert!(limit.allows(address(0), start));
        assert!(!limit.allows(address(0), start));
        assert!((1..1024).all(|number| limit.allows(address(number), start)));
        assert!(!limit.allows(address(5000), start));
        assert!(limit.allows(address(0), start + Duration::from_secs(1)));
    }

    #[test]
    fn only_local_addresses_are_answered() {
        for local in [
            "192.168.1.2",
            "10.0.0.1",
            "172.16.0.1",
            "169.254.1.1",
            "127.0.0.1",
            "100.64.0.1",
        ] {
            assert_eq!(local.parse().map(is_local), Ok(true), "{local}");
        }
        for public in ["8.8.8.8", "172.32.0.1", "100.128.0.1", "::1"] {
            assert_eq!(public.parse().map(is_local), Ok(false), "{public}");
        }
    }
}
