/// A valid classic CAN or CAN FD payload length, represented by its wire code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dlc(u8);

impl Dlc {
    const LENGTHS: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64];

    /// Exact byte length. No padding is implied.
    pub const fn new(len: u8) -> Option<Self> {
        let dlc = Self::round_up(len as usize);
        match dlc {
            Some(d) if d.len() == len as usize => Some(d),
            _ => None,
        }
    }

    /// Smallest legal frame size that fits the payload.
    pub const fn round_up(len: usize) -> Option<Self> {
        if len <= 8 {
            return Some(Self(len as u8));
        }
        let mut i = 9;
        while i < Self::LENGTHS.len() {
            if len <= Self::LENGTHS[i] as usize {
                return Some(Self(i as u8));
            }
            i += 1;
        }
        None
    }

    pub const fn from_code(code: u8) -> Option<Self> {
        if code < 16 { Some(Self(code)) } else { None }
    }
    pub const fn code(self) -> u8 {
        self.0
    }
    pub const fn len(self) -> usize {
        Self::LENGTHS[self.0 as usize] as usize
    }
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}
