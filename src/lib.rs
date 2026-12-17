#![no_std]

mod capabilities;
mod config;
mod datalink;
mod dlc;
mod error;
mod filter;
mod frame;
mod id;
mod router;

pub use capabilities::{BusOffRecovery, LoopbackMode, OneShotMode, SamplePointControl};
pub use config::CanBusConfig;
pub use datalink::{
    CanBusState, CanDataLink, CanErrorCounters, CanRxQueueId, CanRxQueues, TrackedCan,
};
pub use dlc::Dlc;
pub use error::CanError;
pub use filter::{
    CanFilter, CanFilterBackend, CanFilterError, CanFilterHandle, CanFilterManager, CanFilterStore,
    SoftwareCanFilterBackend,
};
pub use frame::{CanFrame, MAX_DATA_LEN};
pub use id::CanId;
pub use router::{CanChannel, CanRouter};

#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(feature = "alloc")]
mod software_filters;
#[cfg(feature = "alloc")]
pub use software_filters::SoftwareFilters;
