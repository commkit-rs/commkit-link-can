use super::{CanFilter, CanFilterBackend, CanFilterError, CanFilterStore};
use crate::{
    CanBusConfig, CanBusState, CanDataLink, CanError, CanErrorCounters, CanFrame, TrackedCan,
};
use commkit::{DataLink, LinkControl};

/// The wrapped controller must accept all subscribed IDs.
pub struct SoftwareCanFilterBackend<L, const N: usize> {
    link: L,
    active: CanFilterStore<N>,
    pending: CanFilterStore<N>,
}

impl<L, const N: usize> SoftwareCanFilterBackend<L, N> {
    pub const fn new(link: L) -> Self {
        Self {
            link,
            active: CanFilterStore::new(),
            pending: CanFilterStore::new(),
        }
    }

    pub fn into_inner(self) -> L {
        self.link
    }
}

impl<L, const N: usize> CanFilterBackend for SoftwareCanFilterBackend<L, N> {
    fn begin(&mut self) {
        self.pending.clear();
    }

    fn add(&mut self, filter: CanFilter) -> Result<(), CanFilterError> {
        self.pending.add(filter)
    }

    fn commit(&mut self) -> Result<(), CanFilterError> {
        core::mem::swap(&mut self.active, &mut self.pending);
        self.pending.clear();
        Ok(())
    }

    fn abort(&mut self) {
        self.pending.clear();
    }
}

impl<L: CanDataLink, const N: usize> DataLink for SoftwareCanFilterBackend<L, N> {
    type Packet = CanFrame;
    type PhysicalConfig = CanBusConfig;
    type Error = CanError;

    fn link_control(&mut self) -> Option<&mut dyn LinkControl> {
        self.link.link_control()
    }

    fn send(&mut self, frame: &CanFrame) -> Result<(), CanError> {
        self.link.send(frame)
    }

    fn recv(&mut self) -> Result<Option<CanFrame>, CanError> {
        for _ in 0..16 {
            let Some(frame) = self.link.recv()? else {
                break;
            };
            if self.active.matches(&frame) {
                return Ok(Some(frame));
            }
        }
        Ok(None)
    }
}

impl<L: CanDataLink, const N: usize> CanDataLink for SoftwareCanFilterBackend<L, N> {
    fn open(&mut self, config: &CanBusConfig) -> Result<(), CanError> {
        self.link.open(config)
    }

    fn close(&mut self) -> Result<(), CanError> {
        self.link.close()
    }

    fn state(&self) -> CanBusState {
        self.link.state()
    }

    fn error_counters(&self) -> CanErrorCounters {
        self.link.error_counters()
    }
}

impl<L: TrackedCan, const N: usize> TrackedCan for SoftwareCanFilterBackend<L, N> {
    fn send_tracked(&mut self, frame: &CanFrame) -> Result<(), CanError> {
        self.link.send_tracked(frame)
    }

    fn poll_tx(&mut self) -> Result<bool, CanError> {
        self.link.poll_tx()
    }

    fn abort_tracked(&mut self) {
        self.link.abort_tracked();
    }
}
