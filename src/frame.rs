use crate::{CanError, Dlc};
use commkit::{ByteTransfer, Bytes, Packet};

use crate::id::CanId;

/// Maximum payload length of a CAN FD frame
pub const MAX_DATA_LEN: usize = 64;

/// A single CAN frame: classic or FD
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanFrame {
    pub id: CanId,
    pub fd: bool,
    pub brs: bool,
    pub rtr: bool,
    data: Bytes<MAX_DATA_LEN>,
}

impl CanFrame {
    /// Checked construction. For RTR, data length represents the requested DLC.
    pub fn new(id: CanId, fd: bool, brs: bool, rtr: bool, data: &[u8]) -> Result<Self, CanError> {
        let frame = Self {
            id,
            fd,
            brs,
            rtr,
            data: Bytes::new(data).map_err(|_| CanError::DataTooLong)?,
        };
        frame.validate()?;
        Ok(frame)
    }

    /// Validate again after changing public routing/format metadata.
    pub fn validate(&self) -> Result<(), CanError> {
        match self.id {
            CanId::Standard(id) if id > 0x7ff => return Err(CanError::InvalidId),
            CanId::Extended(id) if id > 0x1fff_ffff => return Err(CanError::InvalidId),
            _ => {}
        }
        if (!self.fd && self.data.len() > 8) || Dlc::new(self.data.len() as u8).is_none() {
            return Err(CanError::DataTooLong);
        }
        if (self.brs && !self.fd) || (self.rtr && self.fd) {
            return Err(CanError::InvalidFormat);
        }
        Ok(())
    }

    /// The frame's data payload.
    pub fn data(&self) -> &[u8] {
        self.data.as_bytes()
    }
}

impl ByteTransfer for CanFrame {
    fn as_bytes(&self) -> &[u8] {
        self.data()
    }
}

impl Packet for CanFrame {}
