use crate::{
    CanBusConfig, CanBusState, CanDataLink, CanError, CanErrorCounters, CanFilterBackend,
    CanFilterError, CanFilterHandle, CanFilterManager, CanFilterStore, CanFrame, CanRxQueueId,
    CanRxQueues, TrackedCan,
};
use commkit::DataLink;
use core::cell::RefCell;

enum Tx {
    Idle,
    Queued(CanFrame),
    Sending,
    Complete(Result<(), CanError>),
}

struct Slot<'a> {
    handle: Option<CanFilterHandle>,
    rx: &'a mut [Option<CanFrame>],
    head: usize,
    len: usize,
    overrun: bool,
    tx: Tx,
}

impl<'a> Slot<'a> {
    fn new(rx: &'a mut [Option<CanFrame>]) -> Self {
        Self {
            handle: None,
            rx,
            head: 0,
            len: 0,
            overrun: false,
            tx: Tx::Idle,
        }
    }

    fn push(&mut self, frame: CanFrame) {
        if self.len == self.rx.len() {
            self.overrun = true;
            return;
        }
        self.rx[(self.head + self.len) % self.rx.len()] = Some(frame);
        self.len += 1;
    }

    fn pop(&mut self) -> Result<Option<CanFrame>, CanError> {
        if core::mem::take(&mut self.overrun) {
            return Err(CanError::Overrun);
        }
        if self.len == 0 {
            return Ok(None);
        }
        let frame = self.rx[self.head].take();
        self.head = (self.head + 1) % self.rx.len();
        self.len -= 1;
        Ok(frame)
    }
}

struct Bus<'a, L, const S: usize, const N: usize> {
    manager: CanFilterManager<L, S, N>,
    slots: [Slot<'a>; S],
    sending: Option<usize>,
    next: usize,
}

impl<L: TrackedCan + CanFilterBackend, const S: usize, const N: usize> Bus<'_, L, S, N> {
    fn cancel(&mut self, index: usize) {
        if self.sending == Some(index) {
            self.manager.backend.abort_tracked();
            self.sending = None;
        }
        self.slots[index].tx = Tx::Idle;
    }

    fn update(&mut self) -> Result<bool, CanFilterError> {
        let changed = self.manager.update()?;
        for index in 0..S {
            let handle = self.manager.active_handle(index);
            if self.slots[index].handle != handle {
                self.cancel(index);
                let slot = &mut self.slots[index];
                slot.handle = handle;
                slot.len = 0;
                slot.head = 0;
                slot.overrun = false;
            }
        }
        Ok(changed)
    }

    fn advance_tx(&mut self) {
        if let Some(index) = self.sending {
            let result = match self.manager.backend.poll_tx() {
                Ok(false) => return,
                Ok(true) => Ok(()),
                Err(error) => Err(error),
            };
            self.slots[index].tx = Tx::Complete(result);
            self.sending = None;
        }
        for _ in 0..S {
            let index = self.next;
            let slot = &mut self.slots[index];
            if let Tx::Queued(frame) = &slot.tx {
                match self.manager.backend.send_tracked(frame) {
                    Err(CanError::TxBusy) => return,
                    Err(error) => slot.tx = Tx::Complete(Err(error)),
                    Ok(()) => {
                        slot.tx = Tx::Sending;
                        self.sending = Some(index);
                    }
                }
            }
            self.next = (index + 1) % S;
            if self.sending.is_some() {
                break;
            }
        }
    }

    fn poll(
        &mut self,
        mut receive: impl FnMut(&mut L) -> Result<Option<CanFrame>, CanError>,
    ) -> Result<(), CanError> {
        self.advance_tx();
        for _ in 0..16 {
            let Some(frame) = receive(&mut self.manager.backend)? else {
                break;
            };
            for (handle, store) in self.manager.subscriptions() {
                if store.matches(&frame) {
                    self.slots[handle.index].push(frame);
                }
            }
        }
        Ok(())
    }
}

/// A single polling owner shared by cooperative tasks. Each slot borrows an independent RX queue.
pub struct CanRouter<'a, L, const S: usize, const N: usize> {
    bus: RefCell<Bus<'a, L, S, N>>,
}

impl<'a, L: TrackedCan + CanFilterBackend, const S: usize, const N: usize> CanRouter<'a, L, S, N> {
    pub fn new(link: L, queues: [&'a mut [Option<CanFrame>]; S]) -> Self {
        Self {
            bus: RefCell::new(Bus {
                manager: CanFilterManager::new(link),
                slots: queues.map(Slot::new),
                sending: None,
                next: 0,
            }),
        }
    }

    pub fn open_channel(
        &self,
        store: CanFilterStore<N>,
    ) -> Result<CanChannel<'_, 'a, L, S, N>, CanFilterError> {
        let handle = self.bus.borrow_mut().manager.register(store)?;
        Ok(CanChannel {
            router: self,
            handle,
        })
    }

    pub fn edit(
        &self,
        handle: CanFilterHandle,
        edit: impl FnOnce(&mut CanFilterStore<N>) -> Result<(), CanFilterError>,
    ) -> Result<(), CanFilterError> {
        let mut store = self.bus.borrow_mut().manager.store_mut(handle)?.clone();
        edit(&mut store)?;
        *self.bus.borrow_mut().manager.store_mut(handle)? = store;
        Ok(())
    }

    pub fn deregister(&self, handle: CanFilterHandle) -> Result<CanFilterStore<N>, CanFilterError> {
        self.bus.borrow_mut().manager.deregister(handle)
    }

    pub fn update(&self) -> Result<bool, CanFilterError> {
        self.bus.borrow_mut().update()
    }

    pub fn poll(&self) -> Result<(), CanError> {
        self.bus.borrow_mut().poll(L::recv)
    }

    pub fn poll_queue(&self, queue: CanRxQueueId) -> Result<(), CanError>
    where
        L: CanRxQueues,
    {
        self.bus.borrow_mut().poll(|link| link.recv_queue(queue))
    }

    pub fn into_inner(self) -> L {
        self.bus.into_inner().manager.into_inner()
    }
}

/// Logical endpoint. The router owns bus configuration and physical link control.
pub struct CanChannel<'r, 'a, L, const S: usize, const N: usize> {
    router: &'r CanRouter<'a, L, S, N>,
    handle: CanFilterHandle,
}

impl<L, const S: usize, const N: usize> CanChannel<'_, '_, L, S, N> {
    pub fn handle(&self) -> CanFilterHandle {
        self.handle
    }

    fn index(&self, bus: &Bus<'_, L, S, N>) -> Result<usize, CanError> {
        let index = self.handle.index;
        if bus.slots[index].handle != Some(self.handle) {
            return Err(CanError::NotOpen);
        }
        Ok(index)
    }
}

impl<L: TrackedCan + CanFilterBackend, const S: usize, const N: usize> DataLink
    for CanChannel<'_, '_, L, S, N>
{
    type Packet = CanFrame;
    type Error = CanError;
    type PhysicalConfig = CanBusConfig;

    fn send(&mut self, frame: &CanFrame) -> Result<(), CanError> {
        let mut bus = self.router.bus.borrow_mut();
        self.index(&bus)?;
        if bus.sending.is_some()
            || bus
                .slots
                .iter()
                .any(|slot| matches!(slot.tx, Tx::Queued(_)))
        {
            return Err(CanError::TxBusy);
        }
        bus.manager.backend.send(frame)
    }

    fn recv(&mut self) -> Result<Option<CanFrame>, CanError> {
        let mut bus = self.router.bus.borrow_mut();
        let index = self.index(&bus)?;
        bus.slots[index].pop()
    }
}

impl<L: TrackedCan + CanFilterBackend, const S: usize, const N: usize> CanDataLink
    for CanChannel<'_, '_, L, S, N>
{
    fn open(&mut self, _: &CanBusConfig) -> Result<(), CanError> {
        Err(CanError::Unsupported)
    }

    fn close(&mut self) -> Result<(), CanError> {
        let mut bus = self.router.bus.borrow_mut();
        let store = bus
            .manager
            .deregister(self.handle)
            .map_err(|_| CanError::NotOpen)?;
        if bus.update().is_err() {
            bus.manager.restore_pending(self.handle, store);
            return Err(CanError::Unsupported);
        }
        Ok(())
    }

    fn state(&self) -> CanBusState {
        let bus = self.router.bus.borrow();
        if self.index(&bus).is_err() {
            CanBusState::Closed
        } else {
            bus.manager.backend.state()
        }
    }

    fn error_counters(&self) -> CanErrorCounters {
        self.router.bus.borrow().manager.backend.error_counters()
    }
}

impl<L: TrackedCan + CanFilterBackend, const S: usize, const N: usize> TrackedCan
    for CanChannel<'_, '_, L, S, N>
{
    fn send_tracked(&mut self, frame: &CanFrame) -> Result<(), CanError> {
        frame.validate()?;
        let mut bus = self.router.bus.borrow_mut();
        let index = self.index(&bus)?;
        let slot = &mut bus.slots[index];
        if !matches!(slot.tx, Tx::Idle) {
            return Err(CanError::TxBusy);
        }
        slot.tx = Tx::Queued(*frame);
        Ok(())
    }

    fn poll_tx(&mut self) -> Result<bool, CanError> {
        let mut bus = self.router.bus.borrow_mut();
        let index = self.index(&bus)?;
        let slot = &mut bus.slots[index];
        match slot.tx {
            Tx::Idle => Ok(true),
            Tx::Queued(_) | Tx::Sending => Ok(false),
            Tx::Complete(result) => {
                slot.tx = Tx::Idle;
                result.map(|_| true)
            }
        }
    }

    fn abort_tracked(&mut self) {
        let mut bus = self.router.bus.borrow_mut();
        if let Ok(index) = self.index(&bus) {
            bus.cancel(index);
        }
    }
}
