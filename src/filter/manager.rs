use super::{CanFilter, CanFilterBackend, CanFilterError, CanFilterStore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanFilterHandle {
    pub(crate) index: usize,
    generation: u64,
}

#[derive(Clone)]
struct Entry<const N: usize> {
    handle: CanFilterHandle,
    store: CanFilterStore<N>,
}

type Stores<const S: usize, const N: usize> = [Option<Entry<N>>; S];

fn filters<const S: usize, const N: usize>(
    stores: &Stores<S, N>,
) -> impl Iterator<Item = CanFilter> + '_ {
    stores
        .iter()
        .flatten()
        .flat_map(|entry| entry.store.filters().iter().copied())
}

fn covers<const S: usize, const N: usize>(a: &Stores<S, N>, b: &Stores<S, N>) -> bool {
    filters(b).all(|wanted| filters(a).any(|f| f.covers(wanted)))
}

pub struct CanFilterManager<B, const STORES: usize, const FILTERS: usize> {
    pub(crate) backend: B,
    pending: Stores<STORES, FILTERS>,
    active: Stores<STORES, FILTERS>,
    generation: u64,
    initialized: bool,
}

impl<B: CanFilterBackend, const S: usize, const N: usize> CanFilterManager<B, S, N> {
    pub const fn new(backend: B) -> Self {
        Self {
            backend,
            pending: [const { None }; S],
            active: [const { None }; S],
            generation: 0,
            initialized: false,
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// For link I/O. Keep filter configuration under the manager's control.
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn into_inner(self) -> B {
        self.backend
    }

    pub fn register(
        &mut self,
        store: CanFilterStore<N>,
    ) -> Result<CanFilterHandle, CanFilterError> {
        let index = self
            .pending
            .iter()
            .position(Option::is_none)
            .ok_or(CanFilterError::ManagerFull)?;
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or(CanFilterError::ManagerFull)?;
        let handle = CanFilterHandle {
            index,
            generation: self.generation,
        };
        self.pending[index] = Some(Entry { handle, store });
        Ok(handle)
    }

    pub fn store_mut(
        &mut self,
        handle: CanFilterHandle,
    ) -> Result<&mut CanFilterStore<N>, CanFilterError> {
        self.pending
            .get_mut(handle.index)
            .and_then(Option::as_mut)
            .filter(|entry| entry.handle == handle)
            .map(|entry| &mut entry.store)
            .ok_or(CanFilterError::InvalidHandle)
    }

    pub fn deregister(
        &mut self,
        handle: CanFilterHandle,
    ) -> Result<CanFilterStore<N>, CanFilterError> {
        self.store_mut(handle)?;
        Ok(self.pending[handle.index].take().unwrap().store)
    }

    /// Roll back a removal if the router could not commit the filter update.
    pub(crate) fn restore_pending(&mut self, handle: CanFilterHandle, store: CanFilterStore<N>) {
        debug_assert!(self.pending[handle.index].is_none());
        self.pending[handle.index] = Some(Entry { handle, store });
    }

    pub fn subscriptions(&self) -> impl Iterator<Item = (CanFilterHandle, &CanFilterStore<N>)> {
        self.active
            .iter()
            .flatten()
            .map(|entry| (entry.handle, &entry.store))
    }

    pub(crate) fn active_handle(&self, index: usize) -> Option<CanFilterHandle> {
        self.active[index].as_ref().map(|entry| entry.handle)
    }

    fn stage(&mut self) -> Result<(), CanFilterError> {
        for (index, filter) in filters(&self.pending).enumerate() {
            // Keep the earliest equivalent entry, or the broader entry in either order.
            let covered = filters(&self.pending)
                .enumerate()
                .any(|(other, candidate)| {
                    candidate.covers(filter) && (other < index || !filter.covers(candidate))
                });
            if !covered {
                self.backend.add(filter)?;
            }
        }
        self.backend.commit()
    }

    /// Returns whether the backend needed reconfiguration.
    pub fn update(&mut self) -> Result<bool, CanFilterError> {
        let changed = !self.initialized
            || !covers(&self.active, &self.pending)
            || !covers(&self.pending, &self.active);
        if changed {
            self.backend.begin();
            if let Err(error) = self.stage() {
                self.backend.abort();
                return Err(error);
            }
            self.initialized = true;
        }
        self.active.clone_from(&self.pending);
        Ok(changed)
    }
}
