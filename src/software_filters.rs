use crate::{CanFilter, CanFilterBackend, CanFilterError, CanFrame, CanId};
use alloc::vec::Vec;

/// Replaceable desktop filter set. Before the first commit every ID is
/// accepted. Committing an empty list closes the receive gate.
#[derive(Default)]
pub struct SoftwareFilters {
    active: Option<Vec<CanFilter>>,
    staged: Vec<CanFilter>,
}

impl SoftwareFilters {
    pub fn accepts(&self, id: CanId) -> bool {
        self.active
            .as_ref()
            .is_none_or(|list| list.iter().any(|f| f.matches(id)))
    }

    /// Data-frame subscriptions exclude RTR after the first commit.
    pub fn accepts_data(&self, frame: &CanFrame) -> bool {
        self.active.is_none() || (!frame.rtr && self.accepts(frame.id))
    }

    pub fn active(&self) -> Option<&[CanFilter]> {
        self.active.as_deref()
    }
}

impl CanFilterBackend for SoftwareFilters {
    fn begin(&mut self) {
        self.staged.clear()
    }
    fn add(&mut self, filter: CanFilter) -> Result<(), CanFilterError> {
        if !filter.is_valid() {
            return Err(CanFilterError::InvalidFilter);
        }
        self.staged.push(filter);
        Ok(())
    }
    fn abort(&mut self) {
        self.staged.clear()
    }
    fn commit(&mut self) -> Result<(), CanFilterError> {
        core::mem::swap(self.active.get_or_insert_default(), &mut self.staged);
        self.staged.clear();
        Ok(())
    }
}
