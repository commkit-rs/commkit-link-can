use commkit_link_can::{CanError, CanFrame, CanId};
#[test]
fn validates_ids_lengths_and_flags() {
    for len in 0..=65 {
        let bytes = [0; 65];
        let classic = CanFrame::new(CanId::Standard(1), false, false, false, &bytes[..len]);
        assert_eq!(classic.is_ok(), len <= 8);
        let fd = CanFrame::new(CanId::Standard(1), true, false, false, &bytes[..len]);
        assert_eq!(
            fd.is_ok(),
            matches!(len, 0..=8 | 12 | 16 | 20 | 24 | 32 | 48 | 64)
        );
    }
    assert_eq!(
        CanFrame::new(CanId::Standard(0x800), false, false, false, &[]),
        Err(CanError::InvalidId)
    );
    assert_eq!(
        CanFrame::new(CanId::Extended(0x20000000), false, false, false, &[]),
        Err(CanError::InvalidId)
    );
    assert_eq!(
        CanFrame::new(CanId::Standard(0), true, false, true, &[]),
        Err(CanError::InvalidFormat)
    );
    assert_eq!(
        CanFrame::new(CanId::Standard(0), false, true, false, &[]),
        Err(CanError::InvalidFormat)
    );
}
