//! Full 57-packet registry with directions (NET-001-A01).
//!
//! The table below is byte-equal to the frozen `registry.tsv` oracle output
//! (57 rows: 36 clientbound-only, 7 serverbound-only, 14 bidirectional),
//! pinned by a unit test that renders every row and compares it against the
//! fixture. Unknown ids and wrong sides are typed errors, never panics.

use std::fmt;

/// Which side of a connection a packet travels on. The clientbound packets
/// are the ones a server sends to the client (native `ki.c` set); the
/// serverbound packets are the ones a client sends to a server (native
/// `ki.d` set). `ki.a(DataInputStream, boolean)` takes `true` for
/// serverbound and `false` for clientbound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Server -> client (`serverbound == false` in the native decoder).
    Clientbound,
    /// Client -> server (`serverbound == true` in the native decoder).
    Serverbound,
}

impl Side {
    /// Parses the corpus spellings `clientbound` / `serverbound`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "clientbound" => Some(Self::Clientbound),
            "serverbound" => Some(Self::Serverbound),
            _ => None,
        }
    }

    /// The corpus spelling of this side.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clientbound => "clientbound",
            Self::Serverbound => "serverbound",
        }
    }
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One registry entry: packet id, native class name, and both directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketInfo {
    pub id: u8,
    pub class: &'static str,
    pub clientbound: bool,
    pub serverbound: bool,
}

impl PacketInfo {
    #[must_use]
    pub const fn new(id: u8, class: &'static str, clientbound: bool, serverbound: bool) -> Self {
        Self {
            id,
            class,
            clientbound,
            serverbound,
        }
    }

    /// Whether this packet may be sent/received on `side`.
    #[must_use]
    pub const fn allows(self, side: Side) -> bool {
        match side {
            Side::Clientbound => self.clientbound,
            Side::Serverbound => self.serverbound,
        }
    }

    /// Renders the row exactly as one `registry.tsv` data line:
    /// `id \t class \t clientbound \t serverbound` with a 2-hex lowercase id.
    #[must_use]
    pub fn render_tsv_line(self) -> String {
        format!(
            "{:02x}\t{}\t{}\t{}",
            self.id,
            self.class,
            u8::from(self.clientbound),
            u8::from(self.serverbound)
        )
    }
}

/// Errors from registry lookups. The native decoder throws
/// `IOException("Bad packet id N")` for both cases; here they stay distinct
/// typed errors so callers never have to panic or parse messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryError {
    /// No packet with this id is registered (for example `0x1A`).
    UnknownPacketId(u8),
    /// The packet is registered but not allowed on this side.
    WrongSide { packet_id: u8, side: Side },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UnknownPacketId(id) => write!(f, "Bad packet id {id}"),
            Self::WrongSide { packet_id, side } => {
                write!(f, "Bad packet id {packet_id} for {side} side")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// All 57 registered packets, sorted by id. Row-for-row equal to the frozen
/// `registry.tsv` data lines (see the module tests).
pub const REGISTRY: &[PacketInfo] = &[
    PacketInfo::new(0x00, "lz", true, true),
    PacketInfo::new(0x01, "nz", true, true),
    PacketInfo::new(0x02, "mp", true, true),
    PacketInfo::new(0x03, "pe", true, true),
    PacketInfo::new(0x04, "hg", true, false),
    PacketInfo::new(0x05, "s", true, false),
    PacketInfo::new(0x06, "rc", true, false),
    PacketInfo::new(0x07, "a", false, true),
    PacketInfo::new(0x08, "eu", true, false),
    PacketInfo::new(0x09, "ox", true, true),
    PacketInfo::new(0x0A, "ig", true, true),
    PacketInfo::new(0x0B, "af", true, true),
    PacketInfo::new(0x0C, "vh", true, true),
    PacketInfo::new(0x0D, "ev", true, true),
    PacketInfo::new(0x0E, "jv", false, true),
    PacketInfo::new(0x0F, "gx", false, true),
    PacketInfo::new(0x10, "ho", false, true),
    PacketInfo::new(0x11, "jz", true, false),
    PacketInfo::new(0x12, "nm", true, true),
    PacketInfo::new(0x13, "ts", false, true),
    PacketInfo::new(0x14, "mf", true, false),
    PacketInfo::new(0x15, "nd", true, false),
    PacketInfo::new(0x16, "di", true, false),
    PacketInfo::new(0x17, "so", true, false),
    PacketInfo::new(0x18, "jm", true, false),
    PacketInfo::new(0x19, "vt", true, false),
    PacketInfo::new(0x1B, "ql", false, true),
    PacketInfo::new(0x1C, "gj", true, false),
    PacketInfo::new(0x1D, "rv", true, false),
    PacketInfo::new(0x1E, "uh", true, false),
    PacketInfo::new(0x1F, "sv", true, false),
    PacketInfo::new(0x20, "sb", true, false),
    PacketInfo::new(0x21, "pz", true, false),
    PacketInfo::new(0x22, "rg", true, false),
    PacketInfo::new(0x26, "jf", true, false),
    PacketInfo::new(0x27, "ns", true, false),
    PacketInfo::new(0x28, "ux", true, false),
    PacketInfo::new(0x32, "se", true, false),
    PacketInfo::new(0x33, "ef", true, false),
    PacketInfo::new(0x34, "wu", true, false),
    PacketInfo::new(0x35, "tv", true, false),
    PacketInfo::new(0x36, "vw", true, false),
    PacketInfo::new(0x3C, "rm", true, false),
    PacketInfo::new(0x3D, "fn", true, false),
    PacketInfo::new(0x46, "ca", true, false),
    PacketInfo::new(0x47, "fa", true, false),
    PacketInfo::new(0x64, "iw", true, false),
    PacketInfo::new(0x65, "mn", true, true),
    PacketInfo::new(0x66, "qs", false, true),
    PacketInfo::new(0x67, "hq", true, false),
    PacketInfo::new(0x68, "kb", true, false),
    PacketInfo::new(0x69, "mv", true, false),
    PacketInfo::new(0x6A, "oj", true, true),
    PacketInfo::new(0x82, "ui", true, true),
    PacketInfo::new(0x83, "ai", true, false),
    PacketInfo::new(0xC8, "of", true, false),
    PacketInfo::new(0xFF, "yr", true, true),
];

/// Looks up a packet id. Unknown ids are a typed error, never a panic.
pub fn lookup(id: u8) -> Result<&'static PacketInfo, RegistryError> {
    REGISTRY
        .iter()
        .find(|info| info.id == id)
        .ok_or(RegistryError::UnknownPacketId(id))
}

/// Looks up a packet id and checks that it is allowed on `side`, mirroring
/// the native decoder's side gate.
pub fn validate(id: u8, side: Side) -> Result<&'static PacketInfo, RegistryError> {
    let info = lookup(id)?;
    if info.allows(side) {
        Ok(info)
    } else {
        Err(RegistryError::WrongSide {
            packet_id: id,
            side,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{REGISTRY, RegistryError, Side, lookup, validate};

    #[test]
    fn registry_has_57_entries_with_pinned_direction_counts() {
        assert_eq!(REGISTRY.len(), 57);
        let clientbound_only = REGISTRY
            .iter()
            .filter(|info| info.clientbound && !info.serverbound)
            .count();
        let serverbound_only = REGISTRY
            .iter()
            .filter(|info| !info.clientbound && info.serverbound)
            .count();
        let bidirectional = REGISTRY
            .iter()
            .filter(|info| info.clientbound && info.serverbound)
            .count();
        assert_eq!(
            (clientbound_only, serverbound_only, bidirectional),
            (36, 7, 14)
        );
        assert!(REGISTRY.windows(2).all(|pair| pair[0].id < pair[1].id));
    }

    #[test]
    fn registry_rendering_is_byte_equal_to_the_frozen_registry_tsv() {
        let frozen = include_str!("../../../tests/fixtures/network/registry.tsv");
        let mut lines = frozen.lines();
        assert_eq!(lines.next(), Some("id\tclass\tclientbound\tserverbound"));
        let rendered: Vec<String> = REGISTRY.iter().map(|info| info.render_tsv_line()).collect();
        let expected: Vec<&str> = lines.collect();
        assert_eq!(rendered.len(), expected.len());
        for (actual, want) in rendered.iter().zip(expected.iter()) {
            assert_eq!(actual.as_str(), *want);
        }
        // Whole-file byte equality, including the final LF.
        let mut whole = String::from("id\tclass\tclientbound\tserverbound\n");
        for line in &rendered {
            whole.push_str(line);
            whole.push('\n');
        }
        assert_eq!(whole, frozen);
    }

    #[test]
    fn unknown_id_and_wrong_side_are_typed_errors_not_panics() {
        assert_eq!(
            lookup(0x1A).unwrap_err(),
            RegistryError::UnknownPacketId(0x1A)
        );
        assert_eq!(
            validate(0x1A, Side::Clientbound).unwrap_err(),
            RegistryError::UnknownPacketId(0x1A)
        );
        // 0x04 hg is clientbound-only.
        assert_eq!(
            validate(0x04, Side::Serverbound).unwrap_err(),
            RegistryError::WrongSide {
                packet_id: 0x04,
                side: Side::Serverbound
            }
        );
        assert!(validate(0x04, Side::Clientbound).is_ok());
        // 0x0E jv is serverbound-only.
        assert!(validate(0x0E, Side::Clientbound).is_err());
        assert_eq!(lookup(0xFF).unwrap().class, "yr");
        assert_eq!(lookup(0x07).unwrap().class, "a");
    }
}
