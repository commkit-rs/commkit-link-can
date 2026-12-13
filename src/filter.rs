mod manager;
mod software;

pub use manager::{CanFilterHandle, CanFilterManager};
pub use software::SoftwareCanFilterBackend;

use crate::{CanFrame, CanId};
use commkit::{ConfigurableLink, ProfiledLink};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanFilterError {
    InvalidFilter,
    InvalidHandle,
    StoreFull,
    ManagerFull,
    HardwareFull,
    BackendFailure,
}

/// One data-frame subscription. A set mask bit requires equality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanFilter {
    pub id: CanId,
    pub mask: u32,
}

impl CanFilter {
    pub const fn exact(id: CanId) -> Self {
        Self::masked(id, Self::width_mask(id))
    }

    pub const fn masked(id: CanId, mask: u32) -> Self {
        Self { id, mask }
    }

    pub const fn all_standard() -> Self {
        Self::masked(CanId::Standard(0), 0)
    }

    pub const fn all_extended() -> Self {
        Self::masked(CanId::Extended(0), 0)
    }

    const fn width_mask(id: CanId) -> u32 {
        match id {
            CanId::Standard(_) => 0x7ff,
            CanId::Extended(_) => 0x1fff_ffff,
        }
    }

    pub fn is_valid(self) -> bool {
        self.id.is_valid() && self.mask <= Self::width_mask(self.id)
    }

    pub fn matches(self, id: CanId) -> bool {
        self.id.is_extended() == id.is_extended() && (self.id.raw() ^ id.raw()) & self.mask == 0
    }

    pub fn covers(self, other: Self) -> bool {
        self.mask & other.mask == self.mask && self.matches(other.id)
    }
}

#[derive(Clone, Debug)]
pub struct CanFilterStore<const N: usize> {
    entries: [CanFilter; N],
    len: usize,
}

impl<const N: usize> CanFilterStore<N> {
    pub const fn new() -> Self {
        Self {
            entries: [CanFilter::all_standard(); N],
            len: 0,
        }
    }

    pub fn filters(&self) -> &[CanFilter] {
        &self.entries[..self.len]
    }

    pub fn add(&mut self, filter: CanFilter) -> Result<(), CanFilterError> {
        if !filter.is_valid() {
            return Err(CanFilterError::InvalidFilter);
        }
        if self.filters().contains(&filter) {
            return Ok(());
        }
        let slot = self
            .entries
            .get_mut(self.len)
            .ok_or(CanFilterError::StoreFull)?;
        *slot = filter;
        self.len += 1;
        Ok(())
    }

    pub fn remove(&mut self, filter: CanFilter) -> bool {
        let Some(index) = self.filters().iter().position(|f| *f == filter) else {
            return false;
        };
        self.entries.copy_within(index + 1..self.len, index);
        self.len -= 1;
        true
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn matches(&self, frame: &CanFrame) -> bool {
        !frame.rtr && self.filters().iter().any(|f| f.matches(frame.id))
    }
}

impl<const N: usize> Default for CanFilterStore<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Stage a replacement. A failed commit must leave the active configuration intact.
pub trait CanFilterBackend {
    fn begin(&mut self);
    fn add(&mut self, filter: CanFilter) -> Result<(), CanFilterError>;
    fn commit(&mut self) -> Result<(), CanFilterError>;
    fn abort(&mut self);
}

impl<L: ConfigurableLink + CanFilterBackend> CanFilterBackend for ProfiledLink<L>
where
    L::PhysicalConfig: 'static,
{
    fn begin(&mut self) {
        self.inner_mut().begin();
    }

    fn add(&mut self, filter: CanFilter) -> Result<(), CanFilterError> {
        self.inner_mut().add(filter)
    }

    fn commit(&mut self) -> Result<(), CanFilterError> {
        self.inner_mut().commit()
    }

    fn abort(&mut self) {
        self.inner_mut().abort();
    }
}

impl<B: CanFilterBackend> CanFilterBackend for &mut B {
    fn begin(&mut self) {
        (**self).begin();
    }

    fn add(&mut self, filter: CanFilter) -> Result<(), CanFilterError> {
        (**self).add(filter)
    }

    fn commit(&mut self) -> Result<(), CanFilterError> {
        (**self).commit()
    }

    fn abort(&mut self) {
        (**self).abort();
    }
}
