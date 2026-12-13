# commkit-link-can

This crate defines CAN and CAN FD links for [commkit](https://github.com/commkit-rs/commkit). A `CanDataLink` exchanges `CanFrame` packets. When tasks share a bus, `CanFilterManager` combines their subscriptions and `CanRouter` delivers each frame to every matching channel.
