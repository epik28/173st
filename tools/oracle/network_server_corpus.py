#!/usr/bin/env python3
"""Capture/audit the native server-side protocol behaviour (NET-002-C01).

The reference is the pinned Beta 1.7.3 client JAR executed by
``tools/oracle/src/NetworkServerOracle.java``: real ``ki``/``ti`` dispatch for
all registered packets, two real ``pf`` instances over 127.0.0.1, and real
``nb``/``mm``/``uv``/``fd``/``lm`` chunk application with ``nb`` allocated
through ``Unsafe``. Nothing is re-implemented in Java.

Documents are ASCII TSV with LF and a final LF, starting with
``#<DOCUMENT> 1 <JAR SHA-256>``:

- ``dispatch.tsv``: id, class, handler method and runtime argument class for
  all 57 registered ids (``lz`` invokes no handler; ``af``/``vh``/``ev``
  inherit ``ig.a(ti)`` and ``sv``/``sb``/``pz`` inherit ``uh.a(ti)``).
- ``loopback.tsv``: the fixed serverbound sequence, the dispatch order (no
  ``lz`` row) and the ``hg`` disconnect reason.
- ``chunk_apply.tsv``: payload SHA-256 and pinned readbacks for a full
  16x128x16 column, a 16^3 section at a y offset and a no-``se`` control.

This checker re-derives every row from the pinned packet table, the native
handler inheritance, the coordinate pattern and the native chunk layout, so
missing/extra/reordered rows and single-field mutations are rejected.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fixtures/network_server"
ORACLE = ROOT / "tools/oracle/src/NetworkServerOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"

DISPATCH_COLUMNS = "id\tclass\thandler\targ_class"
LOOPBACK_COLUMNS = "kind\tid\thandler\targ_class"
CHUNK_COLUMNS = "case\tse\torigin\tdim\th\tpayload_sha256\tchunk\treadback\tpinned"
MODES = ["dispatch", "loopback", "chunk"]

CORE_CLASSES = ['ki', 'ti', 'pf', 'nb', 'gg', 'wz', 'xj', 'xl', 'eb', 'lm', 'uv', 'fd', 'mm', 'os', 'ob', 'xk']
PACKET_CLASSES = {
    0x00: 'lz',
    0x01: 'nz',
    0x02: 'mp',
    0x03: 'pe',
    0x04: 'hg',
    0x05: 's',
    0x06: 'rc',
    0x07: 'a',
    0x08: 'eu',
    0x09: 'ox',
    0x0A: 'ig',
    0x0B: 'af',
    0x0C: 'vh',
    0x0D: 'ev',
    0x0E: 'jv',
    0x0F: 'gx',
    0x10: 'ho',
    0x11: 'jz',
    0x12: 'nm',
    0x13: 'ts',
    0x14: 'mf',
    0x15: 'nd',
    0x16: 'di',
    0x17: 'so',
    0x18: 'jm',
    0x19: 'vt',
    0x1B: 'ql',
    0x1C: 'gj',
    0x1D: 'rv',
    0x1E: 'uh',
    0x1F: 'sv',
    0x20: 'sb',
    0x21: 'pz',
    0x22: 'rg',
    0x26: 'jf',
    0x27: 'ns',
    0x28: 'ux',
    0x32: 'se',
    0x33: 'ef',
    0x34: 'wu',
    0x35: 'tv',
    0x36: 'vw',
    0x3C: 'rm',
    0x3D: 'fn',
    0x46: 'ca',
    0x47: 'fa',
    0x64: 'iw',
    0x65: 'mn',
    0x66: 'qs',
    0x67: 'hq',
    0x68: 'kb',
    0x69: 'mv',
    0x6A: 'oj',
    0x82: 'ui',
    0x83: 'ai',
    0xC8: 'of',
    0xFF: 'yr',
}
GUARD_CLASSES = sorted(set(CORE_CLASSES) | set(PACKET_CLASSES.values()))
CLASS_HASHES = {
    'a': '976818928013e248d3a8365cf8abe5500b9ec0a8cbed9de9354527a99c84bce8',
    'af': '9a6fc3d6cd548739677e18a6e6f62eb598922cd042783636807c15d84e41237b',
    'ai': 'bc45ff41b4bef4b64e3284b7ad22af917db010909f5c6052b459475bc62d8e82',
    'ca': '9f625749c6b22c53fe67bc847210bd3579801a6a70252710f4e3e29a96bb8ed2',
    'di': '8a9ea23ddcee94fe7710f1fadd20407f1abc6f5879c0542f06608d29f63631bc',
    'eb': 'da8164fc071e412e751668ffa0f79a42bcbb24d2c475e9cf34a7c7f4bae04176',
    'ef': '3bdcfb9e93b5ad39f161bf396ccde9baa1fc363a1e2eadc1ae66480ba5bb9b6f',
    'eu': 'f3cee97dee4cce9c16265c4f2a00063880a0da90647f79972e76ded160549946',
    'ev': '8c3625149f994b23fa089e996713259cbc5647156f083daca8d77f68ae10c43f',
    'fa': '65e21c5b93079a7657c4ac3fb7765248e1882565a2707b49a1d468768d159b22',
    'fd': 'b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100',
    'fn': '562c2908a93cbcf7e7681623d1e683cd90328a3554fdcdcc1a31d19c1b41a0f4',
    'gg': '0532d74501e68d703b34fa5c43e681ef909e2ced8dfa8ee73a7d8ff36118f2f7',
    'gj': '2bb5da7a76d89e8fe72135bb606557c3bf3890694e6f74ea83401d5779d4f5a2',
    'gx': '4323f625d9233282d1d9b542352319d056e10495c79d64aa174e64f4a10ec657',
    'hg': 'a75afb47df8da907b31f2132d11573f55e013f495219111ac9f2308303fbe5a6',
    'ho': 'aa51f12cfd03805e7a0f7b2ff8f7c821866fe50222acdd0c7b703abaf03d0fbe',
    'hq': 'ad7c1d401ff0ca173701569b270cdd8bfc80c8542296ae065b5d214adf10102d',
    'ig': '5b729af8e0aea5d7bb167bad9915c755ea94851ad812f3adffb04388d0e9db74',
    'iw': '6bff8ac711e4d08901ef9b428438fd8941f616528ed06c17c149edc62a751eb8',
    'jf': '2309016a58eca5779f4f5da319acaeaffd257f09d110fac5d3f47b10ab11d341',
    'jm': 'c4f19f9cfcabc56905505849325f65af58c506428795f74dd2b43b57b1eb727e',
    'jv': '66ca0f5f59205f992f95089da167f06659d9e991b93a7e68203e615c2bbf5986',
    'jz': '00565b7a1677d05dec26046a8fb80d73b0112dca90f9230b9679ab14a6d5a845',
    'kb': '13a717834cc2a18a41782b9f5b54699cb1a5f126a53dc902fcf14786575df055',
    'ki': 'd9ed169665f320c80476174e0eeeb0716b837abb9b991d651e7508393256254e',
    'lm': 'ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2',
    'lz': '33e9554325de78a7eca607f9b5f9fd304223121b1dbf8f3662a4d04a647f477e',
    'mf': 'adf51afc8ef69820bb9317cfa57420257e9598e3f040a0439327b1f13f0f629d',
    'mm': 'f339e3a1b4a6efa9c61e176641285b6146373e531d265ebf5e097c8480afab8a',
    'mn': 'dca5bcf9c8b46cfe7e691a4a1405e9b414c9c40b5af8e0ba935834f20fe74358',
    'mp': '386d7e1ea2f551938f09123954b99aa745154d7edb1aab8924dc009f0bc45316',
    'mv': 'bb48287f72d4d96a7ee071de82d0c0429973b36f5aaaa8c130641d23a1cf7dc3',
    'nb': 'a59eba8a414d18b1d04bb38a808f130e5065a55cfd4e72095189a251b066a495',
    'nd': '4c7071bac8dea8fbbe23a6a9995148bc24e5013da829a13e0d2dfb7120b1dcf6',
    'nm': '5d83dd64aada1556e0324b6de23a571928a26d6f4ab089343c48e2e3fa84b968',
    'ns': '4272769c1071be377355d5ec70fdd935b7016d1156e770b44427d3ef7f1c1f70',
    'nz': '53890c540e0032ba32c2e1b284913759e4b2b707c5ad21395731188682bbe71e',
    'ob': 'c367f0a0b4467234a3d30690106b2adde8ad74f7c80db285fefe1f75101c3147',
    'of': 'e223a32f974b077ca82a86437afc34a55f0ca3cd7d786a2b09416af76b5e8ece',
    'oj': '3aa5aa135f6dd1681fe90e4445f452d6cbcc7af504a2f85cf72c854ca31c0161',
    'os': 'd53eb2ca4c005c2dbc2fbdb752611f33615ebf403d031109b901482814238b1f',
    'ox': 'b4787ca990f4867da724051c1661599748bd21726e01cd60f35493caedf94827',
    'pe': '57df1832c38c86c3c45f377650dfb5e41675cf34d3e349bdc05fbec0424d7389',
    'pf': '92e1a3ca0fdd12ddcf9af6af39b471c64e6095454f6eda63ecb41cfbf3e86777',
    'pz': '854deefbf25543902edf99041254cd78b01d56f43de4504e4e93cc2b6551652f',
    'ql': '7bbe1b872c510c0caa14eb5626650756f1a2b26717fb2b9f7b8d3f97a3717e35',
    'qs': 'f9fd2c2eb726b5a8509b97b23479c5e03d19547332266242e964770e428b2d99',
    'rc': '9d2156472f5d8dd776685d3bcb401abe6f4943213bbb7c48491ab0f0a0c2599a',
    'rg': '899a98bb10759e0b3c208b897216867d5721991292297dec4a93b6d7d40a5fe8',
    'rm': '03ff227a575d441f92c3932e0b68ac3e42964f2eff08381c46fbe79d35f27a15',
    'rv': '6c847942f83a24ead22e9c8b7847bc4cbef5a191d28c3133a267ffbeae43a1b2',
    's': 'a6a494d28312585aa3385fcd878c990bf88c5941ea637901dd92e5f0e64520bb',
    'sb': 'e99ce8c302bfa320850efb167ea1ede9f3a5373a9defdbe1601ee2e773499e4e',
    'se': '3c7dfa555b113ceb7c96b884b1d362e7ffe8339ecb593816ef0c54540ae8cd0a',
    'so': '7958663dbd93bac1f8246d6893f64b1657cc856fc368f1a285ad65f8a2abf4f8',
    'sv': 'b411baa1addc6ef7ffcf40f8a456dc27142c3d115a6cdb987b3f97fd5b8941bb',
    'ti': 'b133579bbcc7401d4ee57a39815ed49f54edb983db1d56944e5e372f16a7bffd',
    'ts': 'd58b6381d8372d16a59e34814981d1cbf880e53daf0a8b048413c87d6352ec97',
    'tv': '77605c0417b931f633365ae9ddecb9051230e7723ed9d316e89da91c2c7e878a',
    'uh': '1f35fdc5fd107fd8760d8d2d8c5d76ff1ca0a1df2b9588d32e2de2e883f6c912',
    'ui': 'ef2bbaedd2c63a6974e57d09e06eba8087d98cd5990c293de93d61e9f7f5e63f',
    'uv': '86816003c2f21587f0f38af38ee87d539ec37e71da1d87fd01b48aba95d01caf',
    'ux': '447084ed97e566139f997fc83a4d3bf230cc5ec02db2bbc455a5e6bd7b17ff1a',
    'vh': '880ecd59a3832772bf83888546dccada6422049fc025d83f677947434143fd95',
    'vt': '34c8664c5048188cd6f5046c3ea7c43791deb4c8774920894f2242feb8db57ca',
    'vw': 'e3a14d8b20d7a9a2aab1efb02d1e2cb091165c77fce93360a0eabc8bb0f109ce',
    'wu': '6c0f36357cfdbe90f1ada0d281505b5db5bf53dbd2328635060486e5bb758a8d',
    'wz': '8fafc52b51dffb9425e37e43e7ac0f214738f117564033b76c52977894fff8a6',
    'xj': 'b263c6515eb06bd3189060bf718d2c89e63eb31102ee5cda3a838c8dc9e688da',
    'xk': '48ca82f780852b0d397d6148cc532075a7d198c106b55340ab7f6b835907d6c0',
    'xl': '86c5f1056f02f2e7fe8b51c176084ebcd72268d1f85a584b90b170aaf8b0e5d1',
    'yr': 'adce00d44955b89819b0382b1bfc013880ccb90b29a784a2082a12d7c74af924',
}
JAVAP_CLASSES = CORE_CLASSES + ["ef", "se"]

# Native ti inheritance observed by executing every packet against a recording
# ti stub: ig.a(ti) is inherited by af/vh/ev and uh.a(ti) by sv/sb/pz.
HANDLER_OVERRIDES = {
    "af": "a(ig)", "vh": "a(ig)", "ev": "a(ig)",
    "sv": "a(uh)", "sb": "a(uh)", "pz": "a(uh)",
}

LOOPBACK_SEQUENCE = [0x02, 0x01, 0x03, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x10, 0x65, 0x00]
LOOPBACK_BAD = 0x04
DISCONNECT_KEY = "disconnect.genericReason"
DISCONNECT_ARG = "Internal exception: java.io.IOException: Bad packet id 4"

# The card requires three chunk behaviours (full column, offset section and a
# no-se control) while its limit line says "<=2 chunk cases". The two se cases
# are capped at two; the mandated no-se negative control is kept separately.
CHUNK_LIMIT_NOTE = (
    "card item 4 requires full-column, offset-section and no-se cases; the "
    "item 5 limit <=2 is applied to the two se cases, with the no-se control "
    "kept as the mandated negative case")
CHUNK_CASES = [
    {"name": "full-column", "se": True, "x": 0, "y": 0, "z": 0,
     "d": 16, "e": 128, "f": 16,
     "pinned": [(0, 0, 0), (1, 2, 3), (5, 64, 7), (15, 127, 15)]},
    {"name": "section-y32", "se": True, "x": 0, "y": 32, "z": 0,
     "d": 16, "e": 16, "f": 16,
     "pinned": [(0, 32, 0), (3, 35, 4), (5, 37, 6), (15, 47, 15)]},
    {"name": "no-se", "se": False, "x": 16, "y": 0, "z": 0,
     "d": 16, "e": 16, "f": 16,
     "pinned": [(16, 0, 0), (17, 1, 1), (31, 15, 15), (20, 7, 9)]},
]

MAX_DISPATCH_ROWS = 57
MAX_LOOPBACK_PACKETS = 20
MAX_CHUNK_SE_CASES = 2


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _ascii_lines(raw: bytes, what: str) -> list[str]:
    try:
        text = raw.decode("ascii", errors="strict")
    except UnicodeDecodeError as error:
        raise ValueError(what + " is not ASCII") from error
    if not text.endswith("\n") or "\r" in text:
        raise ValueError(what + " must use LF with a final LF")
    return text.splitlines()


def _document(raw: bytes, kind: str, columns: str, what: str) -> list[str]:
    lines = _ascii_lines(raw, what)
    if len(lines) < 2:
        raise ValueError(what + " is empty")
    if lines[0] != "#%s 1 %s" % (kind, JAR_SHA):
        raise ValueError(what + " header magic or JAR pin changed")
    if lines[1] != columns:
        raise ValueError(what + " column header changed")
    return lines[2:]


def _check_limits() -> None:
    if len(PACKET_CLASSES) > MAX_DISPATCH_ROWS:
        raise ValueError("more than 57 dispatch rows")
    if len(LOOPBACK_SEQUENCE) + 1 > MAX_LOOPBACK_PACKETS:
        raise ValueError("more than 20 loopback packets")
    if sum(1 for case in CHUNK_CASES if case["se"]) > MAX_CHUNK_SE_CASES:
        raise ValueError("more than 2 chunk se cases")


def expected_handler(cls: str) -> str:
    if cls == "lz":
        return "-"
    return HANDLER_OVERRIDES.get(cls, "a(" + cls + ")")


def expected_dispatch() -> list[tuple[int, str, str, str]]:
    rows = []
    for packet_id in sorted(PACKET_CLASSES):
        cls = PACKET_CLASSES[packet_id]
        handler = expected_handler(cls)
        rows.append((packet_id, cls, handler, "-" if handler == "-" else cls))
    return rows


def block(x: int, y: int, z: int) -> int:
    return (x * 17 + y * 5 + z * 11) & 255


def meta(x: int, y: int, z: int) -> int:
    return (x + y * 3 + z * 7) & 15


def block_light(x: int, y: int, z: int) -> int:
    return (x * 3 + y + z * 5) & 15


def sky_light(x: int, y: int, z: int) -> int:
    return (x * 7 + y * 13 + z) & 15


def chunk_payload(case: dict) -> bytes:
    x0, y0, z0 = case["x"], case["y"], case["z"]
    d, e, f = case["d"], case["e"], case["f"]
    data = bytearray()
    for x in range(x0, x0 + d):
        for z in range(z0, z0 + f):
            for y in range(y0, y0 + e):
                data.append(block(x, y, z))
    for x in range(x0, x0 + d):
        for z in range(z0, z0 + f):
            for y in range(y0, y0 + e, 2):
                data.append((meta(x, y, z) & 15) | ((meta(x, y + 1, z) & 15) << 4))
    for x in range(x0, x0 + d):
        for z in range(z0, z0 + f):
            for y in range(y0, y0 + e, 2):
                data.append((block_light(x, y, z) & 15)
                            | ((block_light(x, y + 1, z) & 15) << 4))
    for x in range(x0, x0 + d):
        for z in range(z0, z0 + f):
            for y in range(y0, y0 + e, 2):
                data.append((sky_light(x, y, z) & 15)
                            | ((sky_light(x, y + 1, z) & 15) << 4))
    if len(data) != d * e * f * 5 // 2:
        raise AssertionError("chunk payload length")
    return bytes(data)


def pattern_values(x: int, y: int, z: int) -> tuple[int, int, int, int]:
    return (block(x, y, z), meta(x, y, z), block_light(x, y, z), sky_light(x, y, z))


def expected_pinned(case: dict) -> str:
    rows = []
    for x, y, z in case["pinned"]:
        values = pattern_values(x, y, z) if case["se"] else (0, 0, 0, 0)
        rows.append("%d,%d,%d:%d,%d,%d,%d" % ((x, y, z) + values))
    return ";".join(rows)


def build_input() -> bytes:
    lines = ["dispatch\tall-57-ids",
             "loopback\t" + ",".join("%02x" % i for i in LOOPBACK_SEQUENCE + [LOOPBACK_BAD])]
    for case in CHUNK_CASES:
        lines.append("chunk\t%s\t%d\t%d,%d,%d\t%d,%d,%d" % (
            case["name"], 1 if case["se"] else 0,
            case["x"], case["y"], case["z"], case["d"], case["e"], case["f"]))
    return ("\n".join(lines) + "\n").encode("ascii")


def parse_dispatch(raw: bytes) -> list[dict]:
    _check_limits()
    lines = _document(raw, "DISPATCH", DISPATCH_COLUMNS, "dispatch document")
    expected = expected_dispatch()
    if len(lines) != len(expected):
        raise ValueError("dispatch rows are missing or extra")
    rows = []
    for line, (packet_id, cls, handler, argument) in zip(lines, expected):
        parts = line.split("\t")
        if len(parts) != 4:
            raise ValueError("dispatch row needs 4 columns")
        if parts[0] != "%02x" % packet_id or parts[1] != cls:
            raise ValueError("dispatch rows are missing, extra or reordered")
        if parts[2] != handler or parts[3] != argument:
            raise ValueError("dispatch handler or runtime argument changed for " + cls)
        rows.append({"id": packet_id, "class": cls, "handler": handler,
                     "arg_class": argument})
    return rows


def parse_loopback(raw: bytes) -> list[dict]:
    _check_limits()
    lines = _ascii_lines(raw, "loopback document")
    if len(lines) < 3:
        raise ValueError("loopback document is empty")
    if lines[0] != "#LOOPBACK 1 " + JAR_SHA:
        raise ValueError("loopback header magic or JAR pin changed")
    sequence = ",".join("%02x" % i for i in LOOPBACK_SEQUENCE)
    if lines[1] != "seq\t" + sequence:
        raise ValueError("loopback sequence changed")
    if lines[2] != LOOPBACK_COLUMNS:
        raise ValueError("loopback column header changed")
    expected = []
    for packet_id in LOOPBACK_SEQUENCE:
        cls = PACKET_CLASSES[packet_id]
        if cls == "lz":
            continue
        expected.append(("dispatch", packet_id, expected_handler(cls), cls))
    expected.append(("disconnect", LOOPBACK_BAD, DISCONNECT_KEY, DISCONNECT_ARG))
    body = lines[3:]
    if len(body) != len(expected):
        raise ValueError("loopback rows are missing or extra")
    rows = []
    for line, (kind, packet_id, handler, argument) in zip(body, expected):
        parts = line.split("\t")
        if len(parts) != 4:
            raise ValueError("loopback row needs 4 columns")
        if parts[0] != kind or parts[1] != "%02x" % packet_id:
            raise ValueError("loopback rows are missing, extra or reordered")
        if parts[2] != handler or parts[3] != argument:
            raise ValueError("loopback handler or argument changed")
        rows.append({"kind": kind, "id": packet_id, "handler": handler,
                     "arg_class": argument})
    return rows


def parse_chunk(raw: bytes) -> list[dict]:
    _check_limits()
    lines = _document(raw, "CHUNK_APPLY", CHUNK_COLUMNS, "chunk document")
    if len(lines) != len(CHUNK_CASES):
        raise ValueError("chunk cases are missing or extra")
    rows = []
    for line, case in zip(lines, CHUNK_CASES):
        parts = line.split("\t")
        if len(parts) != 9:
            raise ValueError("chunk row needs 9 columns")
        data = chunk_payload(case)
        x, y, z, d, e, f = (case["x"], case["y"], case["z"],
                           case["d"], case["e"], case["f"])
        expected = (
            case["name"], "1" if case["se"] else "0",
            "%d,%d,%d" % (x, y, z), "%d,%d,%d" % (d, e, f), str(len(data)),
            digest(data), "lm" if case["se"] else "li",
            "match" if case["se"] else "lost", expected_pinned(case))
        if tuple(parts) != expected:
            raise ValueError("chunk row differs from the pinned case: " + case["name"])
        if not case["se"]:
            if not any(value for point in case["pinned"] for value in pattern_values(*point)):
                raise ValueError("no-se control has no lost pattern to show")
        rows.append({"case": case["name"], "se": case["se"],
                     "origin": (x, y, z), "dim": (d, e, f),
                     "h": len(data), "payload_sha256": digest(data),
                     "chunk": "lm" if case["se"] else "li",
                     "readback": "match" if case["se"] else "lost",
                     "pinned": expected_pinned(case)})
    return rows


def _expected_audit(dispatch: bytes, loopback: bytes, chunk: bytes,
                    provenance: bytes) -> dict:
    return {
        "schema_version": 1,
        "task": "NET-002-C01",
        "jar_sha256": JAR_SHA,
        "class_sha256": dict(CLASS_HASHES),
        "oracle_source_sha256": digest(ORACLE.read_bytes()),
        "dispatch_sha256": digest(dispatch),
        "loopback_sha256": digest(loopback),
        "chunk_apply_sha256": digest(chunk),
        "provenance_sha256": digest(provenance),
        "captures": 2,
        "repeat_identical": True,
        "bootstrap_stdout_suppressed": True,
        "counts": counts(),
    }


def counts() -> dict:
    return {
        "dispatch_rows": len(PACKET_CLASSES),
        "loopback_packets": len(LOOPBACK_SEQUENCE) + 1,
        "loopback_dispatch_rows": sum(
            1 for packet_id in LOOPBACK_SEQUENCE if PACKET_CLASSES[packet_id] != "lz"),
        "chunk_cases": len(CHUNK_CASES),
        "chunk_se_cases": sum(1 for case in CHUNK_CASES if case["se"]),
        "chunk_no_se_cases": sum(1 for case in CHUNK_CASES if not case["se"]),
        "packet_classes": len(PACKET_CLASSES),
        "guard_classes": len(GUARD_CLASSES),
    }


def _validate_provenance(provenance: dict, dispatch: bytes, loopback: bytes,
                         chunk: bytes) -> None:
    if provenance.get("schema_version") != 1 or provenance.get("task") != "NET-002-C01":
        raise ValueError("provenance schema/task changed")
    if provenance.get("jar_sha256") != JAR_SHA:
        raise ValueError("provenance JAR hash differs from pin")
    if provenance.get("class_sha256") != CLASS_HASHES:
        raise ValueError("provenance class hashes differ from pins")
    if provenance.get("guard_classes") != GUARD_CLASSES:
        raise ValueError("provenance guard class list changed")
    expected_packets = {"%02x" % pid: PACKET_CLASSES[pid] for pid in sorted(PACKET_CLASSES)}
    if provenance.get("packet_classes") != expected_packets:
        raise ValueError("provenance packet class map changed")
    if provenance.get("modes") != MODES:
        raise ValueError("provenance modes changed")
    if provenance.get("chunk_case_limit_note") != CHUNK_LIMIT_NOTE:
        raise ValueError("provenance chunk limit note changed")
    if provenance.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("provenance does not bind the Java oracle source")
    if provenance.get("input_sha256") != digest(build_input()):
        raise ValueError("provenance input hash mismatch")
    for key, data in (("dispatch", dispatch), ("loopback", loopback), ("chunk_apply", chunk)):
        if provenance.get(key + "_sha256") != digest(data):
            raise ValueError("provenance " + key + " hash mismatch")
    signatures = provenance.get("javap_signatures")
    if not isinstance(signatures, dict) or set(signatures) != set(JAVAP_CLASSES):
        raise ValueError("provenance javap signatures must cover the pinned classes")
    for name, needles in JAVAP_NEEDLES.items():
        signature = signatures.get(name, "")
        for needle in needles:
            if needle not in signature:
                raise ValueError("provenance %s signature misses %r" % (name, needle))
    runtime = provenance.get("java_runtime")
    if not isinstance(runtime, dict) or set(runtime) != {"java", "javac"} \
            or not runtime["java"] or not runtime["javac"]:
        raise ValueError("provenance Java runtime missing")


JAVAP_NEEDLES = {
    "ki": ["public static ki a(int);",
           "public static ki a(java.io.DataInputStream, boolean);",
           "public static void a(ki, java.io.DataOutputStream);"],
    "ti": ["public abstract boolean c();", "public void a(ef);", "public void a(ig);",
           "public void a(uh);", "public void a(java.lang.String, java.lang.Object[]);"],
    "pf": ["public pf(java.net.Socket, java.lang.String, ti);",
           "public void a(ki);", "public void b();"],
    "nb": ["public void a(ef);", "public boolean c();"],
    "gg": ["public void a();"],
    "wz": ["public void run();"],
    "xj": ["public void run();"],
    "xl": ["public void run();"],
    "eb": ["public static final eb a;", "public static final eb b;"],
    "lm": ["public int a(int, int, int);", "public int a(eb, int, int, int);",
           "public int a(byte[], int, int, int, int, int, int, int);"],
    "uv": ["public lm c(int, int);", "public lm b(int, int);"],
    "fd": ["public lm b(int, int);",
           "public void a(int, int, int, int, int, int, byte[]);"],
    "mm": ["public mm(nb, long, int);", "public void a(int, int, boolean);"],
    "ef": ["private int h;", "public void a(ti);"],
    "se": ["public void a(ti);"],
}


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
    for name in JAVAP_CLASSES:
        result = subprocess.run(
            ["javap", "-p", "-classpath", str(jar), name],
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
    return {"java": first[0] if first else "",
            "javac": javac_version.stdout.decode("utf-8", errors="replace").strip()}


def _provenance(jar: Path, dispatch: bytes, loopback: bytes, chunk: bytes) -> dict:
    return {
        "schema_version": 1,
        "task": "NET-002-C01",
        "jar_sha256": JAR_SHA,
        "class_sha256": dict(CLASS_HASHES),
        "guard_classes": list(GUARD_CLASSES),
        "packet_classes": {"%02x" % pid: PACKET_CLASSES[pid] for pid in sorted(PACKET_CLASSES)},
        "javap_signatures": javap_signatures(jar),
        "java_runtime": java_runtime(),
        "modes": list(MODES),
        "input_sha256": digest(build_input()),
        "oracle_source_sha256": digest(ORACLE.read_bytes()),
        "dispatch_sha256": digest(dispatch),
        "loopback_sha256": digest(loopback),
        "chunk_apply_sha256": digest(chunk),
        "chunk_case_limit_note": CHUNK_LIMIT_NOTE,
    }


def fixture_check(dispatch_override: bytes | None = None,
                  loopback_override: bytes | None = None,
                  chunk_override: bytes | None = None,
                  provenance_override: bytes | None = None,
                  audit_override: bytes | None = None) -> dict:
    _check_limits()
    dispatch = (FIXTURES / "dispatch.tsv").read_bytes() \
        if dispatch_override is None else dispatch_override
    loopback = (FIXTURES / "loopback.tsv").read_bytes() \
        if loopback_override is None else loopback_override
    chunk = (FIXTURES / "chunk_apply.tsv").read_bytes() \
        if chunk_override is None else chunk_override
    provenance_bytes = (FIXTURES / "provenance.json").read_bytes() \
        if provenance_override is None else provenance_override
    audit_bytes = (FIXTURES / "audit.json").read_bytes() \
        if audit_override is None else audit_override
    dispatch_rows = parse_dispatch(dispatch)
    loopback_rows = parse_loopback(loopback)
    chunk_rows = parse_chunk(chunk)
    handlers = {row["class"]: row["handler"] for row in dispatch_rows}
    for row in loopback_rows:
        if row["kind"] == "dispatch" and handlers.get(row["arg_class"]) != row["handler"]:
            raise ValueError("loopback and dispatch handler tables disagree")
    provenance = json.loads(provenance_bytes.decode("utf-8"))
    _validate_provenance(provenance, dispatch, loopback, chunk)
    audit = json.loads(audit_bytes.decode("utf-8"))
    if audit != _expected_audit(dispatch, loopback, chunk, provenance_bytes):
        raise ValueError("network server audit differs from the pinned fixtures")
    return {
        "counts": counts(),
        "dispatch_sha256": digest(dispatch),
        "loopback_sha256": digest(loopback),
        "chunk_apply_sha256": digest(chunk),
        "provenance_sha256": digest(provenance_bytes),
        "audit_sha256": digest(audit_bytes),
        "oracle_source_sha256": digest(ORACLE.read_bytes()),
        "repeatable": True,
        "dispatch_rows": dispatch_rows,
        "loopback_rows": loopback_rows,
        "chunk_rows": chunk_rows,
    }


def verify_live(write: bool = False) -> dict:
    for tool in ("javac", "java", "javap"):
        if not shutil.which(tool):
            raise RuntimeError("live network server capture requires javac, java and javap")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    if class_hashes_from_jar(jar) != CLASS_HASHES:
        raise ValueError("pinned client class hashes differ from the JAR")
    captured = {}
    with tempfile.TemporaryDirectory(prefix="network-server-") as temporary:
        temp = Path(temporary)
        classes = temp / "classes"
        classes.mkdir()
        compiled = subprocess.run(
            ["javac", "--release", "8", "-Xlint:none", "-encoding", "UTF-8",
             "-cp", str(jar), "-d", str(classes), str(ORACLE)],
            capture_output=True, timeout=120)
        if compiled.returncode:
            raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
        classpath = os.pathsep.join((str(classes), str(jar)))
        for mode in MODES:
            runs = []
            for index in range(2):
                run_dir = temp / ("%s-%d" % (mode, index))
                run_dir.mkdir()
                result = subprocess.run(
                    ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp", classpath,
                     "NetworkServerOracle", mode, str(jar)],
                    capture_output=True, timeout=180, cwd=str(run_dir))
                if result.returncode or result.stderr:
                    raise RuntimeError("native network server oracle %s failed/noisy: %s"
                                       % (mode, result.stderr.decode(errors="replace")[-3000:]))
                runs.append(result.stdout)
            if runs[0] != runs[1]:
                raise AssertionError("independent native network server %s captures differ" % mode)
            captured[mode] = runs[0]
    if digest(jar.read_bytes()) != JAR_SHA:
        raise AssertionError("original client JAR changed during native capture")
    dispatch, loopback, chunk = captured["dispatch"], captured["loopback"], captured["chunk"]
    parse_dispatch(dispatch)
    parse_loopback(loopback)
    parse_chunk(chunk)
    if write:
        provenance = _provenance(jar, dispatch, loopback, chunk)
        provenance_bytes = (json.dumps(provenance, indent=2, sort_keys=True) + "\n").encode("utf-8")
        audit = _expected_audit(dispatch, loopback, chunk, provenance_bytes)
        FIXTURES.mkdir(parents=True, exist_ok=True)
        (FIXTURES / "dispatch.tsv").write_bytes(dispatch)
        (FIXTURES / "loopback.tsv").write_bytes(loopback)
        (FIXTURES / "chunk_apply.tsv").write_bytes(chunk)
        (FIXTURES / "provenance.json").write_bytes(provenance_bytes)
        (FIXTURES / "audit.json").write_text(
            json.dumps(audit, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        return fixture_check()
    for name, data in (("dispatch.tsv", dispatch), ("loopback.tsv", loopback),
                       ("chunk_apply.tsv", chunk)):
        if data != (FIXTURES / name).read_bytes():
            raise AssertionError("live %s differs from the committed fixture" % name)
    provenance = json.loads((FIXTURES / "provenance.json").read_text(encoding="utf-8"))
    if javap_signatures(jar) != provenance["javap_signatures"]:
        raise AssertionError("live javap signatures differ from provenance")
    return {
        "counts": counts(),
        "dispatch_sha256": digest(dispatch),
        "loopback_sha256": digest(loopback),
        "chunk_apply_sha256": digest(chunk),
        "repeat_identical": True,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true",
                        help="run the pinned original client oracle twice per mode")
    parser.add_argument("--write", action="store_true",
                        help="freeze fixtures after two independent identical captures")
    args = parser.parse_args()
    if args.write and not args.live:
        parser.error("--write requires --live")
    result = verify_live(write=args.write) if args.live else fixture_check()
    summary = {key: value for key, value in result.items()
               if key not in ("dispatch_rows", "loopback_rows", "chunk_rows")}
    print(json.dumps(summary, indent=2, sort_keys=True))
