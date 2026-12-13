use commkit::{ConfigurableLink, DataLink, LinkControl, ProfiledLink};

use crate::config::CanBusConfig;
use crate::error::CanError;
use crate::frame::CanFrame;

/// Fault confinement state of the controller, as defined by ISO 11898-1
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanBusState {
    /// The bus is not open
    Closed,

    /// Normal operation, both error counters below 128
    ErrorActive,

    /// An error counter reached 128. The controller still communicates but signals errors passively
    ErrorPassive,

    /// The transmit error counter passed 255. The controller has disconnected from the bus
    BusOff,
}

/// Transmit and receive error counters (TEC / REC)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CanErrorCounters {
    pub tx: u8,
    pub rx: u8,
}

/// A CAN interface: sends and receives [`CanFrame`]s and can be opened, closed and monitored
pub trait CanDataLink:
    DataLink<Packet = CanFrame, PhysicalConfig = CanBusConfig, Error = CanError>
{
    /// Applies `config` and joins the bus
    fn open(&mut self, config: &CanBusConfig) -> Result<(), CanError>;

    /// Leaves the bus. Frames can no longer be sent or received until reopened.
    fn close(&mut self) -> Result<(), CanError>;

    fn state(&self) -> CanBusState;

    fn error_counters(&self) -> CanErrorCounters;

    fn is_open(&self) -> bool {
        self.state() != CanBusState::Closed
    }
}

/// One outstanding frame. Enqueueing a frame doesn't confirm transmission.
pub trait TrackedCan: CanDataLink {
    fn send_tracked(&mut self, frame: &CanFrame) -> Result<(), CanError>;
    /// Returns true only after successful transmission, or when idle.
    fn poll_tx(&mut self) -> Result<bool, CanError>;
    /// Cancel any outstanding frame before reusing its slot.
    fn abort_tracked(&mut self);
}

impl<L: CanDataLink + ConfigurableLink> CanDataLink for ProfiledLink<L> {
    fn open(&mut self, config: &CanBusConfig) -> Result<(), CanError> {
        if config != &self.active_profile().config {
            return Err(CanError::Unsupported);
        }
        self.cancel_verification();
        self.inner_mut().open(config)
    }

    fn close(&mut self) -> Result<(), CanError> {
        self.cancel_verification();
        self.inner_mut().close()
    }

    fn state(&self) -> CanBusState {
        self.inner().state()
    }

    fn error_counters(&self) -> CanErrorCounters {
        self.inner().error_counters()
    }
}

impl<L: TrackedCan + ConfigurableLink> TrackedCan for ProfiledLink<L> {
    fn send_tracked(&mut self, frame: &CanFrame) -> Result<(), CanError> {
        self.inner_mut().send_tracked(frame)
    }

    fn poll_tx(&mut self) -> Result<bool, CanError> {
        self.inner_mut().poll_tx()
    }

    fn abort_tracked(&mut self) {
        self.inner_mut().abort_tracked()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanRxQueueId(pub u8);

/// Select a hardware FIFO explicitly. Aggregate recv() consumes from the same FIFOs.
pub trait CanRxQueues: CanDataLink {
    fn queue_count(&self) -> usize;
    fn recv_queue(&mut self, queue: CanRxQueueId) -> Result<Option<CanFrame>, CanError>;
}

impl<L: CanRxQueues + ConfigurableLink> CanRxQueues for ProfiledLink<L> {
    fn queue_count(&self) -> usize {
        self.inner().queue_count()
    }

    fn recv_queue(&mut self, queue: CanRxQueueId) -> Result<Option<CanFrame>, CanError> {
        self.inner_mut().recv_queue(queue)
    }
}
