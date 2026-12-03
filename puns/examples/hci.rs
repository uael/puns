//! Bluetooth HCI packets on a UART (H4), declared with `#[derive(Pun)]`, each payload typed by
//! the tags that carry it.
//!
//! `link.rs` reads HCI bytes through a view that tells packets apart by their indicator. Here, a
//! packet is generic over what it carries, as a `Frame<P>` of `ethernet.rs` is: a
//! `Packet<Event<ConnectionComplete>>` is an event packet whose event code is the one of Connection
//! Complete. The values are those of the Bluetooth Core Specification, volume 4, part E.
//!
//! The following table lists what is specific to HCI, and what in the declarations expresses it:
//!
//! | Specific to HCI                                       | Declared with                     |
//! |-------------------------------------------------------|-----------------------------------|
//! | little-endian fields                                  | `u16le`                           |
//! | the indicator before a packet on a UART               | `tag(PacketType = u8c<0x04>)`     |
//! | the event code says what the parameters are           | `tag(EventCode = u8c<0x03>)`      |
//! | the opcode says which command it is                   | `tag(OpCode = u16lec<0x0c03>)`    |
//! | the length of the parameters                          | `size = parameter_length + 2`     |
//! | the number of entries of Number Of Completed Packets  | `len = num_handles`               |
//! | what Command Complete returns for a command           | the trait [`CommandData`]         |
//!
//! `main` writes packets of each kind as typed values, sends each through a [`Socket`] that
//! receives bytes, reads them back as the same type, and asserts that they are equal. It then reads
//! bytes as a packet of any kind, changes bytes, asserts the [`Error`] that the read then returns,
//! and prints `ok`.
#![forbid(unsafe_code)]

use core::{
  cell::OnceCell,
  fmt::Debug,
  future::ready,
  pin::pin,
  task::{Context, Poll, Waker},
};

use puns::{
  Error, Pun, Tag, as_bytes,
  num::{u8c, u16le, u16lec},
  try_pun_ref,
};

// -------------------------------------------------------------------------------------------------
// Packets

/// The indicator of a packet on a UART, when what the packet carries is not known.
///
/// A payload declares its indicator with `#[pun(tag(PacketType = ..))]`.
#[derive(Pun, Debug, Copy, Clone, PartialEq, Eq)]
#[repr(transparent)]
pub struct PacketType(pub u8);

/// A packet on a UART: its indicator, then what it carries.
///
/// By default, what it carries is bytes, of any indicator.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Packet<P: ?Sized + Tag<PacketType> = [u8]> {
  pub packet_type: P::Tag,
  pub data: P,
}

/// Sends and receives packets.
pub trait Socket {
  /// Receives a packet, of any kind.
  fn recv(&self) -> impl Future<Output = &Packet>;
  /// Sends a packet, of any kind.
  fn send<P: ?Sized + Tag<PacketType>>(&self, packet: &Packet<P>) -> impl Future<Output = ()>;
}

// -------------------------------------------------------------------------------------------------
// Commands

/// The opcode of a command, when the command is not known.
///
/// A command declares its opcode with `#[pun(tag(OpCode = ..))]`.
#[derive(Pun, Debug, Copy, Clone, PartialEq, Eq)]
#[repr(transparent)]
pub struct OpCode(pub u16le);

/// A command and its parameters.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(PacketType = u8c<0x01>))]
#[pun(size = parameter_length + 3)]
pub struct Command<P: ?Sized + Tag<OpCode> = [u8]> {
  pub op_code: P::Tag,
  pub parameter_length: u8,
  pub parameters: P,
}

/// A command, and the parameters that the controller returns for it in a [`CommandComplete`].
pub trait CommandData: Tag<OpCode> {
  type ReturnParameters: ?Sized + Pun;
}

/// The Reset command, which has no parameters.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(OpCode = u16lec<0x0c03>))]
pub struct Reset;

impl CommandData for Reset {
  /// The status.
  type ReturnParameters = u8;
}

// -------------------------------------------------------------------------------------------------
// ACL data

/// ACL data.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(PacketType = u8c<0x02>))]
#[pun(size = data_total_length + 4)]
pub struct Acl<P: ?Sized = [u8]> {
  /// The connection handle (12 bits), the packet boundary flag (2 bits) and the broadcast flag
  /// (2 bits).
  pub handle_and_flags: u16le,
  pub data_total_length: u16le,
  pub data: P,
}

// -------------------------------------------------------------------------------------------------
// Events

/// The code of an event, when the event is not known.
///
/// An event declares its code with `#[pun(tag(EventCode = ..))]`.
#[derive(Pun, Debug, Copy, Clone, PartialEq, Eq)]
#[repr(transparent)]
pub struct EventCode(pub u8);

/// An event and its parameters.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(PacketType = u8c<0x04>))]
#[pun(size = parameter_length + 2)]
pub struct Event<P: ?Sized + Tag<EventCode> = [u8]> {
  pub code: P::Tag,
  pub parameter_length: u8,
  pub parameters: P,
}

/// The Connection Complete event.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(EventCode = u8c<0x03>))]
pub struct ConnectionComplete {
  pub status: u8,
  pub handle: u16le,
  pub address: [u8; 6],
  pub link_type: u8,
  pub encryption_enabled: u8,
}

/// The Disconnection Complete event.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(EventCode = u8c<0x05>))]
pub struct DisconnectionComplete {
  pub status: u8,
  pub handle: u16le,
  pub reason: u8,
}

/// The Command Complete event of the command `C`, with what the controller returns for it.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(EventCode = u8c<0x0e>))]
pub struct CommandComplete<C: ?Sized + CommandData> {
  pub num_hci_command_packets: u8,
  pub op_code: C::Tag,
  pub return_parameters: C::ReturnParameters,
}

/// The Command Status event.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(EventCode = u8c<0x0f>))]
pub struct CommandStatus {
  pub status: u8,
  pub num_hci_command_packets: u8,
  pub op_code: OpCode,
}

/// The number of packets completed on a connection, an entry of [`NumberOfCompletedPackets`].
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct CompletedPackets {
  pub handle: u16le,
  pub num_completed_packets: u16le,
}

/// The Number Of Completed Packets event.
///
/// Its entries `T` are a slice of [`CompletedPackets`], or an array of them.
#[derive(Pun, Debug, PartialEq, Eq)]
#[repr(C)]
#[pun(tag(EventCode = u8c<0x13>))]
pub struct NumberOfCompletedPackets<T: ?Sized = [CompletedPackets]> {
  pub num_handles: u8,
  #[pun(len = num_handles)]
  pub completed_packets: T,
}

// -------------------------------------------------------------------------------------------------
// Use

/// A socket that receives the one packet sent to it.
#[derive(Default)]
struct Loopback(OnceCell<Vec<u8>>);

impl Socket for Loopback {
  fn recv(&self) -> impl Future<Output = &Packet> {
    ready(try_pun_ref(&self.0.get().unwrap()[..]).unwrap())
  }

  fn send<P: ?Sized + Tag<PacketType>>(&self, packet: &Packet<P>) -> impl Future<Output = ()> {
    self.0.set(as_bytes(packet).to_vec()).unwrap();
    ready(())
  }
}

/// Returns the output of `future`, which is ready when it is first polled.
fn now<F: Future>(future: F) -> F::Output {
  let Poll::Ready(output) = pin!(future).poll(&mut Context::from_waker(Waker::noop())) else {
    panic!("not ready");
  };
  output
}

/// Sends `packet` through a [`Loopback`], asserts that the packet received is a `Packet<P>` equal
/// to it, and returns its bytes.
fn round_trip<P: ?Sized + Tag<PacketType> + PartialEq + Debug>(packet: &Packet<P>) -> &[u8]
where
  P::Tag: PartialEq + Debug,
{
  let socket = Loopback::default();
  now(socket.send(packet));
  assert_eq!(try_pun_ref(now(socket.recv())), Ok(packet));
  as_bytes(packet)
}

/// Writes packets of each kind, reads them back, and asserts the results.
pub fn main() {
  // ---- Events, written as typed values and read back from their bytes.
  let completed = Packet {
    packet_type: u8c::default(),
    data: Event {
      code: u8c::default(),
      parameter_length: 9,
      parameters: NumberOfCompletedPackets {
        num_handles: 2,
        completed_packets: [
          CompletedPackets { handle: u16le::new(1), num_completed_packets: u16le::new(2) },
          CompletedPackets { handle: u16le::new(3), num_completed_packets: u16le::new(4) },
        ],
      },
    },
  };
  let bytes = round_trip(&completed);
  assert_eq!(bytes, [0x04, 0x13, 9, 2, 1, 0, 2, 0, 3, 0, 4, 0]);
  // The same bytes, with a slice of entries.
  let any: &Packet<Event<NumberOfCompletedPackets>> = try_pun_ref(bytes).unwrap();
  assert_eq!(any.data.parameters.completed_packets, completed.data.parameters.completed_packets);

  let disconnected = Packet {
    packet_type: u8c::default(),
    data: Event {
      code: u8c::default(),
      parameter_length: 4,
      parameters: DisconnectionComplete { status: 0, handle: u16le::new(0x0123), reason: 0x13 },
    },
  };
  round_trip(&disconnected);

  let connected = Packet {
    packet_type: u8c::default(),
    data: Event {
      code: u8c::default(),
      parameter_length: 11,
      parameters: ConnectionComplete {
        status: 0,
        handle: u16le::new(0x0123),
        address: [1, 2, 3, 4, 5, 6],
        link_type: 1,
        encryption_enabled: 0,
      },
    },
  };
  let bytes = round_trip(&connected);

  // ---- Commands, their completion and their status, and ACL data.
  let reset = Packet {
    packet_type: u8c::default(),
    data: Command { op_code: u16lec::default(), parameter_length: 0, parameters: Reset },
  };
  assert_eq!(round_trip(&reset), [0x01, 0x03, 0x0c, 0]);
  let reset_complete = Packet {
    packet_type: u8c::default(),
    data: Event {
      code: u8c::default(),
      parameter_length: 4,
      parameters: CommandComplete::<Reset> {
        num_hci_command_packets: 1,
        op_code: u16lec::default(),
        return_parameters: 0,
      },
    },
  };
  assert_eq!(round_trip(&reset_complete), [0x04, 0x0e, 4, 1, 0x03, 0x0c, 0]);
  let status = Packet {
    packet_type: u8c::default(),
    data: Event {
      code: u8c::default(),
      parameter_length: 4,
      parameters: CommandStatus {
        status: 0,
        num_hci_command_packets: 1,
        op_code: OpCode(u16le::new(0x0406)),
      },
    },
  };
  round_trip(&status);
  let acl = Packet {
    packet_type: u8c::default(),
    data: Acl {
      handle_and_flags: u16le::new(0x2123),
      data_total_length: u16le::new(2),
      data: [7u8, 8],
    },
  };
  assert_eq!(round_trip(&acl), [0x02, 0x23, 0x21, 2, 0, 7, 8]);

  // ---- A packet of any kind, and what its tags do not name.
  let any: &Packet = try_pun_ref(bytes).unwrap();
  assert_eq!((any.packet_type, any.data.len()), (PacketType(0x04), 13));
  let event: &Packet<Event> = try_pun_ref(bytes).unwrap();
  assert_eq!((event.data.code, event.data.parameters.len()), (EventCode(0x03), 11));
  assert_eq!(
    try_pun_ref::<_, Packet<Event<DisconnectionComplete>>>(bytes).err(),
    Some(Error::Size)
  );
  // An indicator, an event code and a parameter length that are not those of the type.
  for (at, value) in [(0, 0x02), (1, 0x05), (2, 10)] {
    let mut bytes = bytes.to_vec();
    bytes[at] = value;
    assert!(matches!(
      try_pun_ref::<_, Packet<Event<ConnectionComplete>>>(&bytes[..]),
      Err(Error::Validity { .. })
    ));
  }
  // Parameters of one entry, where `num_handles` says two.
  let mut short = as_bytes(&completed)[..8].to_vec();
  short[2] = 5;
  assert_eq!(
    try_pun_ref::<_, Packet<Event<NumberOfCompletedPackets>>>(&short[..]).err(),
    Some(Error::Validity { at: 3 })
  );

  println!("ok");
}
