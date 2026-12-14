#!/usr/bin/env python3
"""Capture/audit the native Beta 1.7.3 packet registry and codec (NET-001-C01).

The reference is the pinned client JAR observed through NetworkCodecOracle,
which creates packets only via ``ki.a(id)``, sets/reads fields by reflection,
serializes with ``ki.a(ki, DataOutputStream)`` and deserializes with
``ki.a(DataInputStream, side)``. Directions come from the ``ki.c``/``ki.d``
sets read by reflection in Java; this checker re-derives the expected wire
bytes and decoded fields from ``fields_in`` (truncations, UTF-16BE strings,
raw-bit floats, the 0x33 inflate-into-preallocated-array behaviour and the
0x34 first-``f`` rule) so single-field mutations of any fixture are rejected.

Conventions inside the card schemas:
- stream rows: ``packet`` is ``-`` and ``fields`` is ``cases=refs:id,id,...``
  naming codec cases; the stream side decodes every referenced packet.
- reject/truncated rows: ``fields`` is ``raw=bytes:<hex>`` (``-`` = empty).
- ``0x08 eu`` is ``i16`` on the wire (``readShort``/``writeShort`` in the
  pinned bytecode), although the NET-001 table lists ``i32``; see provenance.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile
import zipfile
import zlib

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fixtures/network"
ORACLE = ROOT / "tools/oracle/src/NetworkCodecOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
INPUT_HEADER = "case\tpacket\tkind\tside\tfields"
NATIVE_HEADER = "case\tstatus\tid\tside\tbytes\tfields_in\tfields_out"
REGISTRY_HEADER = "id\tclass\tclientbound\tserverbound"

GUARD_CLASSES = [
    "ki", "ti", "pf", "nb", "wz", "gg",
    "lz", "nz", "mp", "pe", "hg", "s", "rc", "eu", "ox", "ig", "af", "vh", "ev",
    "jv", "ho", "se", "ef", "wu", "tv", "mn", "yr",
]
CLASS_HASHES = {
    "ki": "d9ed169665f320c80476174e0eeeb0716b837abb9b991d651e7508393256254e",
    "ti": "b133579bbcc7401d4ee57a39815ed49f54edb983db1d56944e5e372f16a7bffd",
    "pf": "92e1a3ca0fdd12ddcf9af6af39b471c64e6095454f6eda63ecb41cfbf3e86777",
    "nb": "a59eba8a414d18b1d04bb38a808f130e5065a55cfd4e72095189a251b066a495",
    "wz": "8fafc52b51dffb9425e37e43e7ac0f214738f117564033b76c52977894fff8a6",
    "gg": "0532d74501e68d703b34fa5c43e681ef909e2ced8dfa8ee73a7d8ff36118f2f7",
    "lz": "33e9554325de78a7eca607f9b5f9fd304223121b1dbf8f3662a4d04a647f477e",
    "nz": "53890c540e0032ba32c2e1b284913759e4b2b707c5ad21395731188682bbe71e",
    "mp": "386d7e1ea2f551938f09123954b99aa745154d7edb1aab8924dc009f0bc45316",
    "pe": "57df1832c38c86c3c45f377650dfb5e41675cf34d3e349bdc05fbec0424d7389",
    "hg": "a75afb47df8da907b31f2132d11573f55e013f495219111ac9f2308303fbe5a6",
    "s": "a6a494d28312585aa3385fcd878c990bf88c5941ea637901dd92e5f0e64520bb",
    "rc": "9d2156472f5d8dd776685d3bcb401abe6f4943213bbb7c48491ab0f0a0c2599a",
    "eu": "f3cee97dee4cce9c16265c4f2a00063880a0da90647f79972e76ded160549946",
    "ox": "b4787ca990f4867da724051c1661599748bd21726e01cd60f35493caedf94827",
    "ig": "5b729af8e0aea5d7bb167bad9915c755ea94851ad812f3adffb04388d0e9db74",
    "af": "9a6fc3d6cd548739677e18a6e6f62eb598922cd042783636807c15d84e41237b",
    "vh": "880ecd59a3832772bf83888546dccada6422049fc025d83f677947434143fd95",
    "ev": "8c3625149f994b23fa089e996713259cbc5647156f083daca8d77f68ae10c43f",
    "jv": "66ca0f5f59205f992f95089da167f06659d9e991b93a7e68203e615c2bbf5986",
    "ho": "aa51f12cfd03805e7a0f7b2ff8f7c821866fe50222acdd0c7b703abaf03d0fbe",
    "se": "3c7dfa555b113ceb7c96b884b1d362e7ffe8339ecb593816ef0c54540ae8cd0a",
    "ef": "3bdcfb9e93b5ad39f161bf396ccde9baa1fc363a1e2eadc1ae66480ba5bb9b6f",
    "wu": "6c0f36357cfdbe90f1ada0d281505b5db5bf53dbd2328635060486e5bb758a8d",
    "tv": "77605c0417b931f633365ae9ddecb9051230e7723ed9d316e89da91c2c7e878a",
    "mn": "dca5bcf9c8b46cfe7e691a4a1405e9b414c9c40b5af8e0ba935834f20fe74358",
    "yr": "adce00d44955b89819b0382b1bfc013880ccb90b29a784a2082a12d7c74af924",
}

# id -> (class, [(field, tag), ...], {str16 field: max code units})
SCHEMAS = {
    0x00: ("lz", [], {}),
    0x01: ("nz", [("a", "i32"), ("b", "str16"), ("c", "i64"), ("d", "i8")], {"b": 16}),
    0x02: ("mp", [("a", "str16")], {"a": 32}),
    0x03: ("pe", [("a", "str16")], {"a": 119}),
    0x04: ("hg", [("a", "i64")], {}),
    0x05: ("s", [("a", "i32"), ("b", "i16"), ("c", "i16"), ("d", "i16")], {}),
    0x06: ("rc", [("a", "i32"), ("b", "i32"), ("c", "i32")], {}),
    0x08: ("eu", [("a", "i16")], {}),
    0x09: ("ox", [("a", "i8")], {}),
    0x0A: ("ig", [("g", "bool8")], {}),
    0x0B: ("af", [("a", "f64"), ("b", "f64"), ("d", "f64"), ("c", "f64"), ("g", "bool8")], {}),
    0x0C: ("vh", [("e", "f32"), ("f", "f32"), ("g", "bool8")], {}),
    0x0D: ("ev", [("a", "f64"), ("b", "f64"), ("d", "f64"), ("c", "f64"),
                 ("e", "f32"), ("f", "f32"), ("g", "bool8")], {}),
    0x0E: ("jv", [("e", "u8"), ("a", "i32"), ("b", "u8"), ("c", "i32"), ("d", "u8")], {}),
    0x10: ("ho", [("a", "i16")], {}),
    0x32: ("se", [("a", "i32"), ("b", "i32"), ("c", "bool8")], {}),
    0x33: ("ef", [("a", "i32"), ("b", "i16"), ("c", "i32"), ("d", "u8"), ("e", "u8"),
                 ("f", "u8"), ("h", "i32"), ("g", "bytes")], {}),
    0x34: ("wu", [("a", "i32"), ("b", "i32"), ("f", "u16"), ("c", "i16s"),
                 ("d", "bytes"), ("e", "bytes")], {}),
    0x35: ("tv", [("a", "i32"), ("b", "u8"), ("c", "i32"), ("d", "u8"), ("e", "u8")], {}),
    0x65: ("mn", [("a", "i8")], {}),
    0xFF: ("yr", [("a", "str16")], {"a": 100}),
}
PACKET_IDS = sorted(SCHEMAS)
# i8 fields whose Java type is byte (nz.d, ox.a); mn.a is an int field.
BYTE_I8_FIELDS = {(0x01, "d"), (0x09, "a")}

MAX_EF_DIM = 16
MAX_EF_H = 4096
MAX_WU_F = 8
MAX_STREAM = 2
MAX_REJECT = 8  # reject + truncated together
EXPECTED_REGISTRY = {"total": 57, "clientbound_only": 36, "serverbound_only": 7,
                     "bidirectional": 14}
DISCREPANCIES = [
    "NET-001 table lists 0x08 eu as i32; pinned client bytecode uses "
    "readShort/writeShort, so eu.a is i16 on the wire (3 bytes total).",
]

DECIMAL = re.compile(r"-?(?:0|[1-9][0-9]*)\Z")
CASE_NAME = re.compile(r"[a-z0-9][a-z0-9-]*\Z")
HEX2 = re.compile(r"[0-9a-f]{2}\Z")
HEX8 = re.compile(r"[0-9a-f]{8}\Z")
HEX16 = re.compile(r"[0-9a-f]{16}\Z")
HEXEVEN = re.compile(r"(?:[0-9a-f]{2})+\Z")
CLASS_NAME = re.compile(r"[a-z][a-z0-9]*\Z")


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _s16(text: str) -> str:
    if not text:
        return "-"
    return text.encode("utf-16-be", "surrogatepass").hex()


def _f64(value: float) -> str:
    return struct.pack(">d", value).hex()


def _f32(value: float) -> str:
    return struct.pack(">f", value).hex()


def _fields(*items) -> str:
    if not items:
        return "-"
    return ";".join("%s=%s:%s" % item for item in items)


# zlib.compress(bytes(range(256)) * 40, 9): 10240 unpacked bytes for 16x16x16.
_EF_MAX_G = (
    "78da6360646266616563e7e0e4e2e6e1e5e3171014121611151397909492969195935750545256515553d7d0d4d2d6d1d5d3"
    "3730343236313533b7b0b4b2b6b1b5b37770747276717573f7f0f4f2f6f1f5f30f080c0a0e090d0b8f888c8a8e898d8b4f48"
    "4c4a4e494d4bcfc8cccacec9cdcb2f282c2a2e292d2bafa8acaaaea9adab6f686c6a6e696d6befe8eceaeee9edeb9f3071d2"
    "e42953a74d9f3173d6ec3973e7cd5fb070d1e2254b972d5fb172d5ea356bd7addfb071d3e62d5bb76ddfb173d7ee3d7bf7ed"
    "3f70f0d0e123478f1d3f71f2d4e93367cf9dbf70f1d2e52b57af5dbf71f3d6ed3b77efdd7ff0f0d1e3274f9f3d7ff1f2d5eb"
    "376fdfbdfff0f1d3e72f5fbf7dfff1f3d7ef3f7ffffd6718f5ffa8ff47fd3feaff51ff8ffa7fd4ffa3fe1ff5ffa8ff47fd3f"
    "eaff51ff8ffa7fd4ffa3fe1ff5ffa8ff47fd3feaff51ff8ffa7fd4ffa3fe1ff5ffa8ff47fd3feaff51ff8ffa7fd4ffa3fe1f"
    "f5ffa8ff47fd3feaff51ff8ffa7f08fa1f00f475ed1e"
)
_EF_TINY_G = "78da6364020000060004"          # zlib of b"\x01\x02", capacity 2
_EF_SHORT_G = "78dacb48cdc9c90700062c0215"    # zlib of b"hello", capacity 20 (zero pad)

# (case, packet, kind, side, fields); grouped codec, stream, reject, truncated.
CASES = [
    ("lz-keepalive", "00", "codec", "clientbound", "-"),
    ("nz-login", "01", "codec", "clientbound",
     _fields(("a", "i32", "123456"), ("b", "str16", _s16("Steve")),
             ("c", "i64", "-42"), ("d", "i8", "-1"))),
    ("mp-prelogin", "02", "codec", "serverbound",
     _fields(("a", "str16", _s16("Player1")))),
    ("mp-prelogin-empty", "02", "codec", "serverbound",
     _fields(("a", "str16", "-"))),
    ("pe-chat-received", "03", "codec", "clientbound",
     _fields(("a", "str16", _s16("Hello, Beta!")))),
    # 'A', surrogate pair U+1F600, lone high surrogate D800, 'B' (5 code units).
    ("pe-chat-sent-surrogates", "03", "codec", "serverbound",
     _fields(("a", "str16", "0041d83dde00d8000042"))),
    ("hg-time", "04", "codec", "clientbound",
     _fields(("a", "i64", "1234567890123"))),
    ("s-equipment", "05", "codec", "clientbound",
     _fields(("a", "i32", "42"), ("b", "i16", "-1"), ("c", "i16", "259"), ("d", "i16", "0"))),
    ("s-equipment-truncate", "05", "codec", "clientbound",
     _fields(("a", "i32", "-1"), ("b", "i16", "74565"), ("c", "i16", "65535"),
             ("d", "i16", "-32769"))),
    ("rc-spawn-position", "06", "codec", "clientbound",
     _fields(("a", "i32", "100"), ("b", "i32", "64"), ("c", "i32", "-200"))),
    ("eu-health", "08", "codec", "clientbound", _fields(("a", "i16", "20"))),
    ("eu-health-truncate", "08", "codec", "clientbound", _fields(("a", "i16", "65535"))),
    ("ox-respawn", "09", "codec", "clientbound", _fields(("a", "i8", "-1"))),
    ("ig-player-movement", "0a", "codec", "serverbound", _fields(("g", "bool8", "1"))),
    ("af-player-position", "0b", "codec", "serverbound",
     _fields(("a", "f64", _f64(100.5)), ("b", "f64", _f64(64.0)), ("d", "f64", _f64(65.62)),
             ("c", "f64", _f64(-30.25)), ("g", "bool8", "1"))),
    ("vh-player-rotation", "0c", "codec", "serverbound",
     _fields(("e", "f32", _f32(90.0)), ("f", "f32", _f32(-45.5)), ("g", "bool8", "0"))),
    # Non-canonical NaN bits canonicalize on write; -0.0 bits are preserved.
    ("vh-player-rotation-nan", "0c", "codec", "serverbound",
     _fields(("e", "f32", "7fc00001"), ("f", "f32", "80000000"), ("g", "bool8", "1"))),
    ("ev-player-posrot", "0d", "codec", "serverbound",
     _fields(("a", "f64", _f64(1.5)), ("b", "f64", _f64(2.5)), ("d", "f64", _f64(3.5)),
             ("c", "f64", _f64(4.5)), ("e", "f32", _f32(180.0)), ("f", "f32", _f32(0.5)),
             ("g", "bool8", "1"))),
    ("jv-mine-block", "0e", "codec", "serverbound",
     _fields(("e", "u8", "1"), ("a", "i32", "100"), ("b", "u8", "63"),
             ("c", "i32", "-50"), ("d", "u8", "2"))),
    ("jv-mine-block-truncate", "0e", "codec", "serverbound",
     _fields(("e", "u8", "511"), ("a", "i32", "-100"), ("b", "u8", "256"),
             ("c", "i32", "200"), ("d", "u8", "-1"))),
    ("ho-hotbar-slot", "10", "codec", "serverbound", _fields(("a", "i16", "8"))),
    ("ho-hotbar-slot-truncate", "10", "codec", "serverbound", _fields(("a", "i16", "65535"))),
    ("se-chunk-visibility", "32", "codec", "clientbound",
     _fields(("a", "i32", "5"), ("b", "i32", "-7"), ("c", "bool8", "1"))),
    ("ef-chunk-max", "33", "codec", "clientbound",
     _fields(("a", "i32", "7"), ("b", "i16", "64"), ("c", "i32", "-9"), ("d", "u8", "16"),
             ("e", "u8", "16"), ("f", "u8", "16"), ("h", "i32", "372"), ("g", "bytes", _EF_MAX_G))),
    ("ef-chunk-tiny", "33", "codec", "clientbound",
     _fields(("a", "i32", "0"), ("b", "i16", "0"), ("c", "i32", "0"), ("d", "u8", "1"),
             ("e", "u8", "1"), ("f", "u8", "1"), ("h", "i32", "10"), ("g", "bytes", _EF_TINY_G))),
    ("ef-chunk-short-inflate", "33", "codec", "clientbound",
     _fields(("a", "i32", "1"), ("b", "i16", "64"), ("c", "i32", "2"), ("d", "u8", "2"),
             ("e", "u8", "2"), ("f", "u8", "2"), ("h", "i32", "13"), ("g", "bytes", _EF_SHORT_G))),
    ("wu-multiple-blocks", "34", "codec", "clientbound",
     _fields(("a", "i32", "10"), ("b", "i32", "64"), ("f", "u16", "3"),
             ("c", "i16s", "1,-2,300"), ("d", "bytes", "010203"), ("e", "bytes", "ff0080"))),
    ("wu-multiple-blocks-empty", "34", "codec", "clientbound",
     _fields(("a", "i32", "0"), ("b", "i32", "0"), ("f", "u16", "0"),
             ("c", "i16s", "-"), ("d", "bytes", "-"), ("e", "bytes", "-"))),
    ("tv-set-block", "35", "codec", "clientbound",
     _fields(("a", "i32", "10"), ("b", "u8", "45"), ("c", "i32", "64"),
             ("d", "u8", "5"), ("e", "u8", "3"))),
    ("tv-set-block-truncate", "35", "codec", "clientbound",
     _fields(("a", "i32", "-1"), ("b", "u8", "511"), ("c", "i32", "-64"),
             ("d", "u8", "256"), ("e", "u8", "-1"))),
    ("mn-close-container", "65", "codec", "clientbound", _fields(("a", "i8", "0"))),
    ("mn-close-container-truncate", "65", "codec", "clientbound", _fields(("a", "i8", "300"))),
    ("yr-disconnect", "ff", "codec", "clientbound",
     _fields(("a", "str16", _s16("Disconnected")))),
    ("stream-clientbound", "-", "stream", "clientbound",
     "cases=refs:hg-time,rc-spawn-position,se-chunk-visibility"),
    ("stream-serverbound", "-", "stream", "serverbound",
     "cases=refs:mp-prelogin,af-player-position,jv-mine-block"),
    # 0x04 hg is clientbound-only; decoding it as serverbound -> IOException.
    ("reject-wrong-side-hg", "04", "reject", "serverbound",
     _fields(("raw", "bytes", "04" + struct.pack(">q", 1234567890123).hex()))),
    ("reject-wrong-side-ho", "10", "reject", "clientbound", _fields(("raw", "bytes", "100003"))),
    ("reject-unknown-id-1a", "1a", "reject", "clientbound", _fields(("raw", "bytes", "1a"))),
    ("reject-string-over-max", "03", "reject", "clientbound", _fields(("raw", "bytes", "030078"))),
    ("reject-string-negative", "03", "reject", "clientbound", _fields(("raw", "bytes", "03ffff"))),
    ("reject-bad-zlib-ef", "33", "reject", "clientbound",
     _fields(("raw", "bytes", "33" + "00000000" + "0040" + "00000000" + "000000"
              + "00000004" + "deadbeef"))),
    # Truncated chat payload: length 5 announced, only 2 chars present -> EOF -> null.
    ("truncated-pe-payload", "03", "truncated", "clientbound",
     _fields(("raw", "bytes", "03000500410042"))),
]
EXPECTED_REJECT_STATUS = {
    "reject-wrong-side-hg": "error:IOException",
    "reject-wrong-side-ho": "error:IOException",
    "reject-unknown-id-1a": "error:IOException",
    "reject-string-over-max": "error:IOException",
    "reject-string-negative": "error:IOException",
    "reject-bad-zlib-ef": "error:IOException",
    "truncated-pe-payload": "ok:null",
}


def build_input_bytes() -> bytes:
    lines = [INPUT_HEADER]
    for case, packet, kind, side, fields in CASES:
        lines.append("\t".join((case, packet, kind, side, fields)))
    return ("\n".join(lines) + "\n").encode("ascii")


def _int(value: str) -> int:
    if not DECIMAL.fullmatch(value):
        raise ValueError("non-decimal value: " + value[:40])
    return int(value)


def _i32(value: str) -> int:
    number = _int(value)
    if not -(2 ** 31) <= number < 2 ** 31:
        raise ValueError("value outside signed i32")
    return number


def _i64(value: str) -> int:
    number = _int(value)
    if not -(2 ** 63) <= number < 2 ** 63:
        raise ValueError("value outside signed i64")
    return number


def _ascii_lines(raw: bytes, what: str) -> list[str]:
    try:
        text = raw.decode("ascii", errors="strict")
    except UnicodeDecodeError as error:
        raise ValueError(what + " is not ASCII") from error
    if not text.endswith("\n") or "\r" in text:
        raise ValueError(what + " must use LF with a final LF")
    return text.splitlines()


def parse_fields(text: str) -> list[tuple[str, str, str]]:
    if text == "-":
        return []
    out = []
    for item in text.split(";"):
        name, eq, rest = item.partition("=")
        tag, colon, value = rest.partition(":")
        if not eq or not colon or not name or not tag:
            raise ValueError("malformed field: " + item[:60])
        out.append((name, tag, value))
    return out


def _bytes_value(value: str) -> bytes:
    if value == "-":
        return b""
    if not HEXEVEN.fullmatch(value):
        raise ValueError("malformed bytes hex")
    return bytes.fromhex(value)


def _validate_value(packet_id: int, name: str, tag: str, value: str) -> None:
    if tag == "i32":
        _i32(value)
    elif tag == "i64":
        _i64(value)
    elif tag in ("i16", "u16", "u8"):
        _i32(value)  # Java int field; wire truncation is pinned by transform checks
    elif tag == "i8":
        number = _i32(value)
        if (packet_id, name) in BYTE_I8_FIELDS and not -128 <= number <= 127:
            raise ValueError("byte-typed i8 field outside -128..127")
    elif tag == "bool8":
        if value not in ("0", "1"):
            raise ValueError("malformed bool8")
    elif tag == "f32":
        if not HEX8.fullmatch(value):
            raise ValueError("malformed f32 raw bits")
    elif tag == "f64":
        if not HEX16.fullmatch(value):
            raise ValueError("malformed f64 raw bits")
    elif tag == "str16":
        maximum = SCHEMAS[packet_id][2].get(name)
        if maximum is None:
            raise ValueError("str16 field without a packet maximum")
        if value == "-":
            return
        if len(value) % 4 != 0 or not HEXEVEN.fullmatch(value):
            raise ValueError("malformed str16 hex")
        if len(value) // 4 > maximum:
            raise ValueError("str16 exceeds packet maximum")
    elif tag == "bytes":
        _bytes_value(value)
    elif tag == "i16s":
        if value == "-":
            return
        for piece in value.split(","):
            number = _i32(piece)
            if not -32768 <= number <= 32767:
                raise ValueError("i16s entry outside short range")
    else:
        raise ValueError("unknown tag " + tag)


def _side_allowed(registry: dict, packet_id: int, side: str) -> bool:
    entry = registry.get(packet_id)
    if entry is None:
        return False
    if side == "clientbound":
        return entry["clientbound"] == 1
    return entry["serverbound"] == 1


def parse_input(raw: bytes, registry: dict) -> list[dict]:
    lines = _ascii_lines(raw, "network input")
    if not lines or lines[0] != INPUT_HEADER:
        raise ValueError("network input header changed")
    cases = []
    seen = set()
    counts = {"codec": 0, "stream": 0, "reject": 0, "truncated": 0}
    codec_by_name = {}
    for line in lines[1:]:
        parts = line.split("\t")
        if len(parts) != 5:
            raise ValueError("network input row needs 5 columns")
        case, packet, kind, side, fields = parts
        if not CASE_NAME.fullmatch(case) or case in seen:
            raise ValueError("duplicate or malformed case name")
        seen.add(case)
        if kind not in counts:
            raise ValueError("unknown input kind " + kind)
        if side not in ("clientbound", "serverbound"):
            raise ValueError("bad side " + side)
        counts[kind] += 1
        fields_list = parse_fields(fields)
        row = {"case": case, "packet": packet, "kind": kind, "side": side,
               "fields": fields, "fields_list": fields_list}
        if kind == "codec":
            if not HEX2.fullmatch(packet):
                raise ValueError("codec packet must be 2-hex id")
            packet_id = int(packet, 16)
            if packet_id not in SCHEMAS:
                raise ValueError("codec packet outside the 21-packet scope")
            if not _side_allowed(registry, packet_id, side):
                raise ValueError("codec side not allowed for packet " + packet)
            expected = SCHEMAS[packet_id][1]
            if [(n, t) for n, t, _ in fields_list] != expected:
                raise ValueError("codec fields do not match schema order for " + case)
            for name, tag, value in fields_list:
                _validate_value(packet_id, name, tag, value)
            _validate_codec_limits(packet_id, fields_list)
            codec_by_name[case] = row
        elif kind == "stream":
            if packet != "-":
                raise ValueError("stream packet column must be -")
            if len(fields_list) != 1 or fields_list[0][:2] != ("cases", "refs"):
                raise ValueError("stream fields must be cases=refs:...")
            row["refs"] = fields_list[0][2].split(",")
            if not row["refs"] or any(not CASE_NAME.fullmatch(r) for r in row["refs"]):
                raise ValueError("malformed stream refs")
        elif kind in ("reject", "truncated"):
            if not HEX2.fullmatch(packet):
                raise ValueError("reject packet must be 2-hex id")
            packet_id = int(packet, 16)
            if kind == "truncated" and packet_id not in SCHEMAS:
                raise ValueError("truncated packet outside codec scope")
            if [(n, t) for n, t, _ in fields_list] != [("raw", "bytes")]:
                raise ValueError("reject/truncated fields must be raw=bytes:...")
            raw_bytes = _bytes_value(fields_list[0][2])
            if raw_bytes and raw_bytes[0] != packet_id:
                raise ValueError("reject raw first byte disagrees with packet id")
            row["raw_hex"] = "-" if not raw_bytes else raw_bytes.hex()
        cases.append(row)
    if counts["stream"] > MAX_STREAM:
        raise ValueError("more than 2 stream cases")
    if counts["reject"] + counts["truncated"] > MAX_REJECT:
        raise ValueError("more than 8 reject/truncated cases")
    covered = {int(row["packet"], 16) for row in cases if row["kind"] == "codec"}
    if covered != set(PACKET_IDS):
        raise ValueError("codec cases must cover all 21 in-scope packets")
    for row in cases:
        if row["kind"] != "stream":
            continue
        for ref in row["refs"]:
            target = codec_by_name.get(ref)
            if target is None:
                raise ValueError("stream ref is not a codec case: " + ref)
            if not _side_allowed(registry, int(target["packet"], 16), row["side"]):
                raise ValueError("stream ref packet not allowed on stream side: " + ref)
    return cases


def _validate_codec_limits(packet_id: int, fields_list) -> None:
    values = {name: value for name, _, value in fields_list}
    if packet_id == 0x33:
        for name in ("d", "e", "f"):
            dim = _i32(values[name])
            if not 1 <= dim <= MAX_EF_DIM:
                raise ValueError("ef dimension outside 1..16")
        h_value = _i32(values["h"])
        if not 0 <= h_value <= MAX_EF_H:
            raise ValueError("ef h outside 0..4096")
        if h_value != len(_bytes_value(values["g"])):
            raise ValueError("ef input h must equal g length")
    if packet_id == 0x34:
        f_value = _i32(values["f"])
        if not 0 <= f_value <= MAX_WU_F:
            raise ValueError("wu f outside 0..8")
        c_entries = [] if values["c"] == "-" else values["c"].split(",")
        if len(c_entries) != f_value:
            raise ValueError("wu |c| must equal f")
        if len(_bytes_value(values["d"])) != f_value or len(_bytes_value(values["e"])) != f_value:
            raise ValueError("wu |d| and |e| must equal f in C01")


def _canon_f32(bits: int) -> int:
    if bits & 0x7F800000 == 0x7F800000 and bits & 0x007FFFFF:
        return 0x7FC00000
    return bits


def _canon_f64(bits: int) -> int:
    if bits & 0x7FF0000000000000 == 0x7FF0000000000000 and bits & 0x000FFFFFFFFFFFFF:
        return 0x7FF8000000000000
    return bits


def _signed(value: int, bits: int) -> int:
    value &= (1 << bits) - 1
    return value - (1 << bits) if value >= 1 << (bits - 1) else value


def encode_packet(packet_id: int, fields_list) -> bytes:
    out = bytearray([packet_id])
    values = {name: value for name, _, value in fields_list}
    for name, tag, value in fields_list:
        if tag == "i32":
            out += struct.pack(">i", _i32(value))
        elif tag == "i64":
            out += struct.pack(">q", _i64(value))
        elif tag in ("i16", "u16"):
            out += struct.pack(">H", _i32(value) & 0xFFFF)
        elif tag == "i8":
            out.append(_i32(value) & 0xFF)
        elif tag == "u8":
            number = _i32(value)
            if packet_id == 0x33:  # ef d/e/f are written as value-1
                number -= 1
            out.append(number & 0xFF)
        elif tag == "bool8":
            out.append(int(value))
        elif tag == "f32":
            out += struct.pack(">I", _canon_f32(int(value, 16)))
        elif tag == "f64":
            out += struct.pack(">Q", _canon_f64(int(value, 16)))
        elif tag == "str16":
            data = _bytes_value(value)
            out += struct.pack(">h", len(data) // 2)
            out += data
        elif tag == "bytes":
            if packet_id == 0x34 and name in ("d", "e"):
                out += _bytes_value(value)  # whole arrays, not limited to f on write
            else:
                out += _bytes_value(value)
        elif tag == "i16s":
            if packet_id == 0x34:
                entries = [] if value == "-" else [_i32(p) for p in value.split(",")]
                for entry in entries[: _i32(values["f"]) & 0xFFFF]:
                    out += struct.pack(">h", entry)
            else:  # pragma: no cover - i16s only occurs on wu
                raise ValueError("i16s outside wu")
        else:  # pragma: no cover
            raise ValueError("unknown tag " + tag)
    return bytes(out)


def expected_fields_out(packet_id: int, fields_list) -> str:
    if not fields_list:
        return "-"
    values = {name: value for name, _, value in fields_list}
    out = []
    for name, tag, value in fields_list:
        if tag in ("i32", "i64"):
            rendered = str(_i32(value) if tag == "i32" else _i64(value))
        elif tag == "i16":
            rendered = str(_signed(_i32(value), 16))
        elif tag == "u16":
            rendered = str(_i32(value) & 0xFFFF)
        elif tag == "i8":
            rendered = str(_signed(_i32(value), 8))
        elif tag == "u8":
            if packet_id == 0x33:
                rendered = str(((_i32(value) - 1) & 0xFF) + 1)
            else:
                rendered = str(_i32(value) & 0xFF)
        elif tag == "bool8":
            rendered = value
        elif tag == "f32":
            rendered = "%08x" % _canon_f32(int(value, 16))
        elif tag == "f64":
            rendered = "%016x" % _canon_f64(int(value, 16))
        elif tag == "str16":
            rendered = "-" if value == "-" else value.lower()
        elif tag == "bytes":
            if packet_id == 0x33 and name == "g":
                rendered = _ef_decoded_hex(values)
            elif packet_id == 0x34 and name in ("d", "e"):
                count = _i32(values["f"]) & 0xFFFF
                data = _bytes_value(value)[:count]
                rendered = data.hex() if data else "-"
            else:
                data = _bytes_value(value)
                rendered = data.hex() if data else "-"
        elif tag == "i16s":
            count = _i32(values["f"]) & 0xFFFF
            entries = [] if value == "-" else [str(_i32(p)) for p in value.split(",")][:count]
            rendered = ",".join(entries) if entries else "-"
        else:  # pragma: no cover
            raise ValueError("unknown tag " + tag)
        out.append("%s=%s:%s" % (name, tag, rendered))
    return ";".join(out)


def _ef_decoded_hex(values: dict) -> str:
    dims = [_i32(values[name]) for name in ("d", "e", "f")]
    capacity = dims[0] * dims[1] * dims[2] * 5 // 2
    compressed = _bytes_value(values["g"])
    try:
        inflated = zlib.decompressobj().decompress(compressed)
    except zlib.error as error:
        raise ValueError("ef g does not inflate") from error
    data = inflated[:capacity]
    data += b"\x00" * (capacity - len(data))
    return data.hex() if data else "-"


def parse_registry(raw: bytes) -> dict:
    lines = _ascii_lines(raw, "network registry")
    if not lines or lines[0] != REGISTRY_HEADER:
        raise ValueError("network registry header changed")
    registry = {}
    counts = {"clientbound_only": 0, "serverbound_only": 0, "bidirectional": 0}
    previous = -1
    for line in lines[1:]:
        parts = line.split("\t")
        if len(parts) != 4:
            raise ValueError("registry row needs 4 columns")
        packet_hex, cls, clientbound, serverbound = parts
        if not HEX2.fullmatch(packet_hex) or not CLASS_NAME.fullmatch(cls):
            raise ValueError("malformed registry row")
        if clientbound not in ("0", "1") or serverbound not in ("0", "1"):
            raise ValueError("registry directions must be 0/1")
        if clientbound == "0" and serverbound == "0":
            raise ValueError("registry packet allowed on neither side")
        packet_id = int(packet_hex, 16)
        if packet_id <= previous:
            raise ValueError("registry ids must be strictly increasing")
        previous = packet_id
        registry[packet_id] = {"class": cls, "clientbound": int(clientbound),
                               "serverbound": int(serverbound)}
        if clientbound == "1" and serverbound == "1":
            counts["bidirectional"] += 1
        elif clientbound == "1":
            counts["clientbound_only"] += 1
        else:
            counts["serverbound_only"] += 1
    expected = dict(EXPECTED_REGISTRY)
    expected["total"] = len(registry)
    if len(registry) != EXPECTED_REGISTRY["total"] or counts != {
            k: EXPECTED_REGISTRY[k] for k in counts}:
        raise ValueError("registry counts are not 57 = 36/7/14")
    for packet_id in PACKET_IDS:
        entry = registry.get(packet_id)
        if entry is None or entry["class"] != SCHEMAS[packet_id][0]:
            raise ValueError("registry misses or misnames an in-scope packet")
    return {"rows": registry, "counts": counts, "row_count": len(registry)}


def parse_native(raw: bytes, input_cases: list[dict]) -> dict:
    lines = _ascii_lines(raw, "network native capture")
    if not lines or lines[0] != NATIVE_HEADER:
        raise ValueError("network native header changed")
    if "Reached end of stream" in raw.decode("ascii"):
        raise ValueError("bootstrap stdout leaked into native TSV")
    rows = []
    by_name = {row["case"]: row for row in input_cases}
    if len(lines) - 1 != len(input_cases):
        raise ValueError("native row count differs from input case count")
    for line, expected_case in zip(lines[1:], input_cases):
        parts = line.split("\t")
        if len(parts) != 7:
            raise ValueError("native row needs 7 columns")
        case, status, packet_hex, side, byte_hex, fields_in, fields_out = parts
        if case != expected_case["case"]:
            raise ValueError("native rows are missing, extra or reordered")
        if side != expected_case["side"]:
            raise ValueError("native side differs from input for " + case)
        kind = expected_case["kind"]
        _validate_hex_column(byte_hex)
        if kind == "codec":
            packet_id = int(expected_case["packet"], 16)
            if status != "ok" or packet_hex != expected_case["packet"]:
                raise ValueError("codec native status/id mismatch for " + case)
            if fields_in != expected_case["fields"]:
                raise ValueError("codec fields_in differs from input for " + case)
            expected_bytes = encode_packet(packet_id, expected_case["fields_list"])
            if byte_hex != _hex_or_dash(expected_bytes):
                raise ValueError("codec wire bytes differ from fields_in for " + case)
            if fields_out != expected_fields_out(packet_id, expected_case["fields_list"]):
                raise ValueError("codec fields_out differs from decoded wire for " + case)
        elif kind == "stream":
            if status != "ok":
                raise ValueError("stream native status mismatch for " + case)
            joined = b""
            ids, ins, outs = [], [], []
            for ref in expected_case["refs"]:
                target = by_name[ref]
                packet_id = int(target["packet"], 16)
                joined += encode_packet(packet_id, target["fields_list"])
                ids.append(target["packet"])
                ins.append("%s:%s" % (target["packet"], target["fields"]))
                outs.append("%s:%s" % (target["packet"],
                                       expected_fields_out(packet_id, target["fields_list"])))
            if packet_hex != "|".join(ids):
                raise ValueError("stream id sequence mismatch for " + case)
            if byte_hex != _hex_or_dash(joined):
                raise ValueError("stream wire bytes mismatch for " + case)
            if fields_in != "|".join(ins) or fields_out != "|".join(outs):
                raise ValueError("stream fields mismatch for " + case)
        else:
            expected_status = EXPECTED_REJECT_STATUS.get(case)
            if expected_status is None:
                raise ValueError("unpinned reject/truncated case " + case)
            if status != expected_status:
                raise ValueError("reject status mismatch for " + case)
            if kind == "truncated" and status != "ok:null":
                raise ValueError("truncated case must be ok:null, not an error")
            if kind == "reject" and not status.startswith("error:"):
                raise ValueError("reject case must be an error, not ok:null")
            if packet_hex != expected_case["packet"] or fields_in != expected_case["fields"]:
                raise ValueError("reject id/fields_in mismatch for " + case)
            if byte_hex != expected_case["raw_hex"] or fields_out != "-":
                raise ValueError("reject bytes/fields_out mismatch for " + case)
        rows.append({"case": case, "status": status, "id": packet_hex, "side": side,
                     "bytes": byte_hex, "fields_in": fields_in, "fields_out": fields_out})
    return {"rows": rows, "row_count": len(rows)}


def _validate_hex_column(value: str) -> None:
    if value != "-" and not HEXEVEN.fullmatch(value):
        raise ValueError("malformed bytes column")


def _hex_or_dash(data: bytes) -> str:
    return data.hex() if data else "-"


def configured_jar() -> Path:
    configured = os.environ.get("MINECRAFT_BETA_173_JAR")
    if configured:
        return Path(configured).expanduser().resolve(strict=True)
    config = ROOT / "config/local.toml"
    if config.is_file():
        for line in config.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if line.startswith("client_jar") and "=" in line:
                return (ROOT / line.split("=", 1)[1].strip().strip('"')).resolve(strict=True)
    raise ValueError("MINECRAFT_BETA_173_JAR/config client_jar not configured")


def class_hashes_from_jar(jar: Path) -> dict:
    with zipfile.ZipFile(jar) as archive:
        return {name: digest(archive.read(name + ".class")) for name in GUARD_CLASSES}


def javap_signatures(jar: Path) -> dict:
    signatures = {}
    for name in GUARD_CLASSES:
        result = subprocess.run(["javap", "-p", "-classpath", str(jar), name],
                                capture_output=True, timeout=60)
        if result.returncode or result.stderr:
            raise RuntimeError("javap failed for " + name + ": "
                               + result.stderr.decode(errors="replace")[-1000:])
        signatures[name] = result.stdout.decode("ascii").strip()
    return signatures


def java_runtime() -> dict:
    java_version = subprocess.run(["java", "-version"], capture_output=True, timeout=60)
    first = java_version.stderr.decode("utf-8", errors="replace").splitlines()
    javac_version = subprocess.run(["javac", "-version"], capture_output=True, timeout=60)
    return {"java": first[0] if first else "", "javac": javac_version.stdout.decode(
        "utf-8", errors="replace").strip()}


def _one_capture(jar: Path, run_dir: Path, input_bytes: bytes) -> dict:
    classes = run_dir / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(
        ["javac", "--release", "8", "-Xlint:none", "-encoding", "UTF-8",
         "-cp", str(jar), "-d", str(classes), str(ORACLE)],
        capture_output=True, timeout=120)
    if compiled.returncode:
        raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
    outputs = {}
    classpath = os.pathsep.join((str(classes), str(jar)))
    for mode in ("registry", "codec", "stream", "reject"):
        command = ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp", classpath,
                   "NetworkCodecOracle", mode, str(jar)]
        result = subprocess.run(command, input=input_bytes if mode != "registry" else b"",
                                capture_output=True, timeout=180)
        if result.returncode or result.stderr:
            raise RuntimeError("native network oracle %s failed/noisy: %s"
                               % (mode, result.stderr.decode(errors="replace")[-3000:]))
        if b"Reached end of stream" in result.stdout:
            raise AssertionError("bootstrap stdout leaked into " + mode + " output")
        outputs[mode] = result.stdout
    return outputs


def _counts(input_cases: list[dict], registry_info: dict) -> dict:
    kinds = {"codec": 0, "stream": 0, "reject": 0, "truncated": 0}
    for row in input_cases:
        kinds[row["kind"]] += 1
    return {"input_cases": len(input_cases), "codec": kinds["codec"],
            "stream": kinds["stream"], "reject": kinds["reject"],
            "truncated": kinds["truncated"],
            "registry_rows": registry_info["row_count"],
            **registry_info["counts"]}


def _assemble(outputs: dict) -> tuple[bytes, bytes]:
    registry = (REGISTRY_HEADER + "\n").encode("ascii") + outputs["registry"]
    native = ((NATIVE_HEADER + "\n").encode("ascii") + outputs["codec"]
              + outputs["stream"] + outputs["reject"])
    return registry, native


def _provenance(jar: Path, input_bytes: bytes, registry_bytes: bytes, native_bytes: bytes) -> dict:
    return {
        "schema_version": 1,
        "task": "NET-001-C01",
        "jar_sha256": JAR_SHA,
        "class_sha256": dict(CLASS_HASHES),
        "guard_classes": list(GUARD_CLASSES),
        "packet_classes": {"%02x" % pid: SCHEMAS[pid][0] for pid in PACKET_IDS},
        "javap_signatures": javap_signatures(jar),
        "java_runtime": java_runtime(),
        "discrepancies": list(DISCREPANCIES),
        "oracle_source_sha256": digest(ORACLE.read_bytes()),
        "input_sha256": digest(input_bytes),
        "native_sha256": digest(native_bytes),
        "registry_sha256": digest(registry_bytes),
        "modes": ["registry", "codec", "stream", "reject"],
    }


def _validate_provenance(provenance: dict, input_bytes: bytes, registry_bytes: bytes,
                         native_bytes: bytes) -> None:
    if provenance.get("schema_version") != 1 or provenance.get("task") != "NET-001-C01":
        raise ValueError("provenance schema/task changed")
    if provenance.get("jar_sha256") != JAR_SHA:
        raise ValueError("provenance JAR hash differs from pin")
    if provenance.get("class_sha256") != CLASS_HASHES:
        raise ValueError("provenance class hashes differ from pins")
    if provenance.get("guard_classes") != GUARD_CLASSES:
        raise ValueError("provenance guard class list changed")
    if provenance.get("packet_classes") != {"%02x" % p: SCHEMAS[p][0] for p in PACKET_IDS}:
        raise ValueError("provenance packet class map changed")
    if provenance.get("discrepancies") != DISCREPANCIES:
        raise ValueError("provenance discrepancy notes changed")
    if provenance.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("provenance does not bind the Java oracle source")
    if provenance.get("input_sha256") != digest(input_bytes):
        raise ValueError("provenance input hash mismatch")
    if provenance.get("native_sha256") != digest(native_bytes):
        raise ValueError("provenance native hash mismatch")
    if provenance.get("registry_sha256") != digest(registry_bytes):
        raise ValueError("provenance registry hash mismatch")
    if provenance.get("modes") != ["registry", "codec", "stream", "reject"]:
        raise ValueError("provenance modes changed")
    signatures = provenance.get("javap_signatures")
    if not isinstance(signatures, dict) or set(signatures) != set(GUARD_CLASSES):
        raise ValueError("provenance javap signatures must cover all guard classes")
    ki_sig = signatures["ki"]
    for needle in ("public static ki a(int)",
                   "public static ki a(java.io.DataInputStream, boolean)",
                   "public static void a(ki, java.io.DataOutputStream)",
                   "public static java.lang.String a(java.io.DataInputStream, int)",
                   "private static java.util.Set c;",
                   "private static java.util.Set d;"):
        if needle not in ki_sig:
            raise ValueError("provenance ki javap signature missing: " + needle)
    for name in GUARD_CLASSES[6:]:
        sig = signatures[name]
        if "public void a(java.io.DataInputStream)" not in sig \
                or "public void a(java.io.DataOutputStream)" not in sig:
            raise ValueError("provenance packet signature incomplete for " + name)
    runtime = provenance.get("java_runtime")
    if not isinstance(runtime, dict) or set(runtime) != {"java", "javac"} \
            or not runtime["java"] or not runtime["javac"]:
        raise ValueError("provenance Java runtime missing")


def _expected_audit(input_bytes: bytes, registry_bytes: bytes, native_bytes: bytes,
                    provenance_bytes: bytes, counts: dict) -> dict:
    return {
        "schema_version": 1,
        "task": "NET-001-C01",
        "jar_sha256": JAR_SHA,
        "class_sha256": dict(CLASS_HASHES),
        "oracle_source_sha256": digest(ORACLE.read_bytes()),
        "input_sha256": digest(input_bytes),
        "native_sha256": digest(native_bytes),
        "registry_sha256": digest(registry_bytes),
        "provenance_sha256": digest(provenance_bytes),
        "captures": 2,
        "repeat_identical": True,
        "bootstrap_stdout_suppressed": True,
        "counts": counts,
    }


def fixture_check(native_override: bytes | None = None,
                  registry_override: bytes | None = None,
                  input_override: bytes | None = None,
                  provenance_override: bytes | None = None,
                  audit_override: bytes | None = None) -> dict:
    registry_bytes = (FIXTURES / "registry.tsv").read_bytes() \
        if registry_override is None else registry_override
    input_bytes = (FIXTURES / "input.tsv").read_bytes() \
        if input_override is None else input_override
    native_bytes = (FIXTURES / "native.tsv").read_bytes() \
        if native_override is None else native_override
    provenance_bytes = (FIXTURES / "provenance.json").read_bytes() \
        if provenance_override is None else provenance_override
    audit_bytes = (FIXTURES / "audit.json").read_bytes() \
        if audit_override is None else audit_override
    registry_info = parse_registry(registry_bytes)
    input_cases = parse_input(input_bytes, registry_info["rows"])
    if input_bytes != build_input_bytes():
        raise ValueError("network input fixture differs from the pinned case matrix")
    native_info = parse_native(native_bytes, input_cases)
    provenance = json.loads(provenance_bytes.decode("utf-8"))
    _validate_provenance(provenance, input_bytes, registry_bytes, native_bytes)
    counts = _counts(input_cases, registry_info)
    audit = json.loads(audit_bytes.decode("utf-8"))
    expected_audit = _expected_audit(input_bytes, registry_bytes, native_bytes,
                                     provenance_bytes, counts)
    if audit != expected_audit:
        raise ValueError("network audit differs from the pinned fixtures")
    return {
        "counts": counts,
        "input_sha256": digest(input_bytes),
        "native_sha256": digest(native_bytes),
        "registry_sha256": digest(registry_bytes),
        "provenance_sha256": digest(provenance_bytes),
        "audit_sha256": digest(audit_bytes),
        "oracle_source_sha256": digest(ORACLE.read_bytes()),
        "repeatable": True,
        "input_cases": input_cases,
        "native_rows": native_info["rows"],
        "registry": registry_info["rows"],
        "registry_counts": registry_info["counts"],
    }


def verify_live(write: bool = False) -> dict:
    if not all(shutil.which(name) for name in ("javac", "java", "javap")):
        raise RuntimeError("live network capture requires javac, java and javap")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    if class_hashes_from_jar(jar) != CLASS_HASHES:
        raise ValueError("pinned client class hashes differ from the JAR")
    input_bytes = build_input_bytes()
    with tempfile.TemporaryDirectory(prefix="network-native-") as temporary:
        temp = Path(temporary)
        first = _one_capture(jar, temp / "first", input_bytes)
        second = _one_capture(jar, temp / "second", input_bytes)
    if first != second:
        raise AssertionError("independent native network captures differ")
    if digest(jar.read_bytes()) != JAR_SHA:
        raise AssertionError("original client JAR changed during native capture")
    registry_bytes, native_bytes = _assemble(first)
    registry_info = parse_registry(registry_bytes)
    input_cases = parse_input(input_bytes, registry_info["rows"])
    parse_native(native_bytes, input_cases)
    counts = _counts(input_cases, registry_info)
    if write:
        provenance = _provenance(jar, input_bytes, registry_bytes, native_bytes)
        provenance_bytes = (json.dumps(provenance, indent=2, sort_keys=True) + "\n").encode("utf-8")
        audit = _expected_audit(input_bytes, registry_bytes, native_bytes,
                                provenance_bytes, counts)
        FIXTURES.mkdir(parents=True, exist_ok=True)
        (FIXTURES / "input.tsv").write_bytes(input_bytes)
        (FIXTURES / "registry.tsv").write_bytes(registry_bytes)
        (FIXTURES / "native.tsv").write_bytes(native_bytes)
        (FIXTURES / "provenance.json").write_bytes(provenance_bytes)
        (FIXTURES / "audit.json").write_text(
            json.dumps(audit, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    else:
        if registry_bytes != (FIXTURES / "registry.tsv").read_bytes():
            raise AssertionError("live registry output differs from committed fixture")
        if native_bytes != (FIXTURES / "native.tsv").read_bytes():
            raise AssertionError("live native output differs from committed fixture")
        if input_bytes != (FIXTURES / "input.tsv").read_bytes():
            raise AssertionError("live input differs from committed fixture")
    result = fixture_check() if write else None
    if result is not None:
        return result
    return {"counts": counts, "input_sha256": digest(input_bytes),
            "native_sha256": digest(native_bytes), "registry_sha256": digest(registry_bytes),
            "repeat_identical": True}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true",
                        help="run the pinned original client packet oracle twice")
    parser.add_argument("--write", action="store_true",
                        help="freeze fixtures after two independent identical captures")
    args = parser.parse_args()
    if args.write and not args.live:
        parser.error("--write requires --live")
    result = verify_live(write=args.write) if args.live else fixture_check()
    summary = {key: value for key, value in result.items()
               if key not in ("input_cases", "native_rows", "registry")}
    print(json.dumps(summary, indent=2, sort_keys=True))
