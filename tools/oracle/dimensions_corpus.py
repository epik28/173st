#!/usr/bin/env python3
"""DIMENSIONS-001-C01 native portal/transport/weather-multi corpus: strict TSV and pins.

The reference is the original Beta 1.7.3 client JAR observed through
DimensionsPortalOracle, DimensionsTransportOracle and the additive multi-tick
mode of WeatherNativeOracle. Nothing here re-implements a portal, travel or
transport formula; the fixtures are native output and every consumer must
reproduce them exactly. The 8:1 travel scale is the one bytecode-derived
input: it comes from the constants in Minecraft.m()V, which is never executed
(it requires the GUI client); that fact is recorded in every travel row.
"""

import argparse
import base64
from collections import namedtuple
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
PORTAL_SOURCE = ROOT / "tools/oracle/src/DimensionsPortalOracle.java"
TRANSPORT_SOURCE = ROOT / "tools/oracle/src/DimensionsTransportOracle.java"
WEATHER_SOURCE = ROOT / "tools/oracle/src/WeatherNativeOracle.java"
LIGHT_SOURCE = ROOT / "tools/oracle/src/LightUpdateOracle.java"
FIXTURE = ROOT / "tests/fixtures/dimensions"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
INPUT_SHA256 = "716a59184465cd2da981654b97674289737f75f9e62dea98257b37df1a9f6d03"
WEATHER_EXISTING_NATIVE_SHA256 = "db40bfc641f96e768098dfa1a05cf971fbce7ed77cbe5f14155cb00cf9c92ca4"
WEATHER_EXISTING_QUERY_SHA256 = "cbbde8de02f7dbef6e3ae2bc69e501eff7e5bd155fd92f73207006396a7102f2"

# Same order and identity as the Java CLASSES tables (portal and transport).
CLASS_HASHES = {
    "xa": "8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa",
    "rh": "b29262494d6c942c3f2484eccfeb3db6e5703c348bb999b6fb8b0667fa56cbda",
    "wd": "b18bebc5ad5a3812851978fe028cb4e442b0b7c0f5ba8e17891fe6bd2c519651",
    "ay": "07b496f27b0231b2aeca007c4574b39e7351e6d4b3c505126265aa78b9eed832",
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "ei": "5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef",
    "sn": "b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be",
    "ls": "b70fbb1499cd1b37ef27dd5dec7637c7338439ef03fe13012dca93fb2326d078",
    "gs": "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202",
    "dc": "87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493",
    "ak": "8e393149f4893f19e06508be0a54761538b267f1c4ec5364b02589175b42df62",
    "jp": "f4806b9b574a1d6302d8a15d2a4a8a456985696a4cc8f73369b09731102f14b2",
    "yq": "f50b918dc91679185ed42e84ef5e16262ec9f69ab3c84fb9cd083db3ceda79c6",
    "ye": "c2b8b1a3b04e577928d52784949d650a3ffeb7febc790398e223bb82ce0d6f26",
    "ur": "30be0f464733c50f744fb8a0dd7fcd7b37350fe1639538402601d19c2ef3c136",
    "fz": "f1a2e8afeb5edf3dacbeb8c36a1c5ad2d33b7954120a2c98d13a4dbf3225a48d",
    "yl": "44e61245ccb4ef2d60c9d6a939c7dcdd51d92ee842b8e7d6e216ba8082ef3702",
    "pc": "470aed07685d5fd4a53bec9e39b9aa190b8f507a9ae4e3f1e2ab31e8bd9efe7d",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "gm": "f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7",
    "rl": "0fde13e2e152fe7bd32f30586a49799286e0679c865ef714bc901062ff2b93c7",
    "vd": "3d1b3135c75626f8a7ff71c9d10db731a7a079c595d72ffd61f10ee788353c39",
    "qn": "aeb19db6852f0c77ce3593242ca056296350bc0949aeee8450de389a295202fc",
    "lm": "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2",
    "hd": "e9afaa1a42a6717bb4d401bb8c9ed1f4b620e8d784f65548ed412f4cc8981d90",
    "kd": "0457caac86b92eb1aec91a7135e1c02648c9f79275657a23257de704418cc48f",
    "xv": "2d6974e40ffc09c47b58ae1149dd9587513aa97dd89f569640b13603836901ee",
    "iz": "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6",
    "hl": "403c67f6e31523ad11931b707effdaedf34a49154b9e1138b7d55ef5b3b1f665",
    "in": "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63",
    "eq": "81a4cf4a682b2c830e78160d944aa71342e2f6b6d415863c9f18600b08cd191f",
    "wi": "ef5df5cdcd5ba63d8802f5bc539c8e164681eb173ef74586c369ae483415bb50",
    "ln": "2fc4925a07555360820ccc20648a7026ac13e5acafc643b3e0b039051c555d24",
    "cl": "084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343",
    "wt": "0147951c7b3b7036b4a79066dd932651a90351c698c9d0a121180fdaab6ab8e9",
    "bf": "91ea8f33aeab62056fe9f2f9435ceba79138ce4421a92baf87bf9a3d93adf979",
    "qy": "500a13a82592d4aa09a9b36de409138962f7a43e31f5bd6906976d4d01630c83",
    "ud": "c8f7c75b4ed4938efaa958e809c0a615cf8902ded88a87e1d3b98e3221d337a8",
    "net.minecraft.client.Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
}
CLASS_NAMES = tuple(CLASS_HASHES)

JAVAP_SIGNATURES = [
    "xa.a(I)Lxa;", "xa.e()V", "xa.a(Lfd;)V", "xa.b()Lcl;", "rh.<init>()V", "wd.<init>()V", "wd.a()V", "wd.e()V",
    "ay.<init>()V", "fd.<init>(Lfd;Lxa;)V", "fd.a(III)I", "fd.c(II)Llm;", "fd.b(Leq;Lln;)Z", "fd.f(IIII)Z",
    "fd.c(IIIII)V", "fd.d(III)Z", "fd.e(III)I", "fd.f(III)Lln;", "fd.h(III)Z", "fd.m()V", "fd.a(Lsn;)Ljava/util/List;",
    "ei.<init>(Lei;)V", "ei.b()J", "ei.c()I", "ei.d()I", "ei.e()I", "ei.f()J", "ei.g()J", "ei.i()I", "ei.j()Ljava/lang/String;",
    "ei.k()I", "ei.m()Z", "ei.n()I", "ei.o()Z", "ei.p()I",
    "ak.a_(Lfd;III)Z", "ak.b(Lfd;IIII)V", "ak.a(Lfd;IIILsn;)V", "ak.b(Lxp;IIII)Z",
    "yq.c(Lfd;III)V", "yq.b(Lfd;IIII)V", "ye.a(Liz;Lgs;Lfd;IIII)Z",
    "ur.<init>()V", "ur.a(Lfd;Lsn;)V", "ur.b(Lfd;Lsn;)Z", "ur.c(Lfd;Lsn;)Z",
    "gs.S()V", "sn.S()V", "sn.c(DDDFF)V", "sn.e(DDD)V", "sn.b(DDD)V",
    "fz.<init>(Lfd;DDD)V", "fz.w_()V", "fz.a(Lsn;I)Z", "fz.a(Lgs;)Z",
    "yl.<init>(Lfd;DDDI)V", "yl.w_()V", "yl.a(Lgs;)Z", "pc.h(Lfd;III)Z", "pc.d(I)Z",
    "uu.aq:Luu;", "uu.as:Lyq;", "uu.bf:Lak;", "uu.aH:Luu;", "uu.y:Luu;", "gm.B:Lgm;", "gm.c:[Lgm;", "gm.b:Ljava/util/Random;",
    "rl.<init>(II)V", "vd.<init>(I)V", "qn.<init>(Lfd;J)V", "lm.<init>(Lfd;II)V", "lm.c()V", "hd.<init>(Lkd;DD)V",
    "kd.a(DD)Lkd;", "xv.<init>(Lfd;)V", "net.minecraft.client.Minecraft.m()V (bytecode-derived scale, NOT executed)",
]

INPUT_HEADER = "case\toracle\tscenario\tticks\tseed\tparams"
PORTAL_PREFIX = "#DIMENSIONS_PORTAL_NATIVE\t1\tjar=" + JAR_SHA + "\tobsidian=49\tfire=51\tportal=90"
TRANSPORT_PREFIX = "#DIMENSIONS_TRANSPORT_NATIVE\t1\tjar=" + JAR_SHA + "\trail=66\twood=5\tstick=280"
ROW_HEADER = "case\tseq\tkind\tpayload"
WEATHER_MULTI_CLASSES = ("fd", "ei", "xa", "rh", "wd", "xv", "kd", "lm")

MAX_BYTES = 8 * 1024 * 1024
MAX_ROWS = 100000
CASE_ID = re.compile(r"[A-Za-z0-9_.:-]{1,96}")
DECIMAL = re.compile(r"0|-?[1-9][0-9]*")
HEX8 = re.compile(r"[0-9a-f]{8}")
HEX16 = re.compile(r"[0-9a-f]{16}")
SHA = re.compile(r"[0-9a-f]{64}")
COORDS = re.compile(r"-?[0-9]+,-?[0-9]+,-?[0-9]+")

Case = namedtuple("Case", ("id", "oracle", "scenario", "ticks", "seed", "params"))

def _ye(axis, mutation, frame, fire, click):
    return "axis=%s;mutation=%s;frame=%s;fire=%s;click=%s;item=259" % (axis, mutation, frame, fire, click)

CASES = (
    Case("portal-activate-x", "portal", "portal-ye", 0, 42, _ye("x", "none", "4,64,8", "5,65,8", "5,64,8,1")),
    Case("portal-activate-z", "portal", "portal-ye", 0, 42, _ye("z", "none", "8,64,4", "8,65,5", "8,64,5,1")),
    Case("portal-activate-missing-geometric-corner", "portal", "portal-ye", 0, 42,
         _ye("x", "missing-geometric-corner", "4,64,8", "5,65,8", "5,64,8,1")),
    Case("portal-invalid-missing-side", "portal", "portal-ye", 0, 42,
         _ye("x", "missing-side", "4,64,8", "5,65,8", "5,64,8,1")),
    Case("portal-invalid-missing-bottom", "portal", "portal-ye", 0, 42,
         _ye("x", "missing-bottom", "4,64,8", "5,65,8", "5,64,8,1")),
    Case("portal-invalid-stone-inside", "portal", "portal-ye", 0, 42,
         _ye("x", "stone-inside", "4,64,8", "5,65,8", "5,64,8,1")),
    Case("portal-invalid-width3", "portal", "portal-ye", 0, 42,
         _ye("x", "width3", "4,64,8", "5,65,8", "5,64,8,1")),
    Case("portal-invalid-fire-not-on-obsidian", "portal", "portal-ye", 0, 42,
         _ye("x", "fire-not-on-obsidian", "4,64,8", "5,65,8", "5,64,8,1")),
    Case("portal-activate-direct-ak", "portal", "portal-direct-ak", 0, 42,
         "axis=x;mutation=none;frame=4,64,8;fire=5,65,8;item=-"),
    Case("portal-destroy", "portal", "portal-destroy", 0, 42,
         "axis=x;mutation=none;frame=4,64,8;fire=5,65,8;item=-"),
    Case("portal-contact-positive", "portal", "portal-contact", 0, 42, "cell=5,65,8;z_before=5;a_before=false"),
    Case("portal-contact-zero", "portal", "portal-contact", 0, 42, "cell=5,65,8;z_before=0;a_before=false"),
    Case("travel-overworld-to-nether", "portal", "travel-existing", 0, 42,
         "from_dim=0;to_dim=-1;from=80.5,64,-40.5;method=ur.a"),
    Case("travel-nether-to-overworld", "portal", "travel-existing", 0, 42,
         "from_dim=-1;to_dim=0;from=10.0625,64,-5.0625;method=ur.a"),
    Case("travel-create-portal", "portal", "travel-create", 0, 42,
         "from_dim=0;to_dim=-1;from=80.5,64,-40.5;method=ur.b+ur.c+ur.b"),
    Case("boat-dry-norider", "transport", "boat", 5, 42, "water=dry;rider=false;pos=8.5,64.3,8.5;motion=0.1,0,0;rider_motion=-"),
    Case("boat-dry-rider", "transport", "boat", 5, 42, "water=dry;rider=true;pos=8.5,64.3,8.5;motion=0.1,0,0;rider_motion=0.25,0,-0.1"),
    Case("boat-partial-norider", "transport", "boat", 5, 42, "water=partial;rider=false;pos=8.5,64,8.5;motion=0.1,0,0;rider_motion=-"),
    Case("boat-partial-rider", "transport", "boat", 5, 42, "water=partial;rider=true;pos=8.5,64,8.5;motion=0.1,0,0;rider_motion=0.25,0,-0.1"),
    Case("boat-full-norider", "transport", "boat", 5, 42, "water=full;rider=false;pos=8.5,64.5,8.5;motion=0.1,0,0;rider_motion=-"),
    Case("boat-full-rider", "transport", "boat", 5, 42, "water=full;rider=true;pos=8.5,64.5,8.5;motion=0.1,0,0;rider_motion=0.25,0,-0.1"),
    Case("boat-damage-drop", "transport", "boat-damage", 0, 42, "amount=5;pos=8.5,64.3,8.5"),
    Case("minecart-straight-x", "transport", "minecart", 3, 42, "rail=66;meta=1;axis=x;pos=8.5,65,8.5;motion=0.1,0,0;type=0"),
    Case("minecart-mount-type0", "transport", "minecart-mount", 0, 42, "type=0;pos=8.5,65,8.5"),
    Case("mw-rain-cross", "weather-multi", "weather-multi", 3, 42,
         "rain=false;rain_time=1;thunder=false;thunder_time=1000;rain_intensity=0;thunder_intensity=0;flash=0;no_weather=false"),
    Case("mw-thunder-cross", "weather-multi", "weather-multi", 3, 7,
         "rain=true;rain_time=1000;thunder=false;thunder_time=1;rain_intensity=0.5;thunder_intensity=0.99;flash=2;no_weather=false"),
    Case("mw-no-cross", "weather-multi", "weather-multi", 3, 1,
         "rain=true;rain_time=50;thunder=true;thunder_time=60;rain_intensity=0.2;thunder_intensity=0.3;flash=0;no_weather=false"),
    Case("mw-nether-no-weather", "weather-multi", "weather-multi", 3, 42,
         "rain=false;rain_time=1;thunder=false;thunder_time=1;rain_intensity=0.2;thunder_intensity=0.99;flash=2;no_weather=true"),
)
PORTAL_CASES = tuple(c for c in CASES if c.oracle == "portal")
TRANSPORT_CASES = tuple(c for c in CASES if c.oracle == "transport")
WEATHER_CASES = tuple(c for c in CASES if c.oracle == "weather-multi")
MAX_TICKS = 5


class DimensionsError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def input_bytes():
    rows = [INPUT_HEADER]
    for case in CASES:
        rows.append("\t".join((case.id, case.oracle, case.scenario, str(case.ticks), str(case.seed), case.params)))
    return ("\n".join(rows) + "\n").encode("ascii")


def pinned_jar(path):
    path = Path(path).resolve()
    if not path.is_file() or sha256(path.read_bytes()) != JAR_SHA:
        raise DimensionsError("wrong or missing pinned client JAR")
    return path


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(name.replace(".", "/") + ".class")) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as exc:
        raise DimensionsError("cannot verify pinned JAR class entries: %s" % exc) from exc


def decimal(text, lo, hi, context):
    if not DECIMAL.fullmatch(text):
        raise DimensionsError("%s: noncanonical decimal %r" % (context, text[:40]))
    value = int(text)
    if not lo <= value <= hi:
        raise DimensionsError("%s: decimal outside domain %r" % (context, text[:40]))
    return value


def lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise DimensionsError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise DimensionsError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise DimensionsError(label + " requires final LF")
    if "\r" in text:
        raise DimensionsError(label + " must use LF endings")
    rows = text[:-1].split("\n")
    if len(rows) > MAX_ROWS:
        raise DimensionsError(label + " exceeds 100000 rows")
    return rows


def _int(value, context):
    return decimal(value, -(1 << 31), (1 << 31) - 1, context)


def _nonneg(value, context):
    return decimal(value, 0, (1 << 31) - 1, context)


def _bool(value, context):
    if value not in ("true", "false"):
        raise DimensionsError(context + ": expected true/false")
    return value == "true"


def _hex(value, size, context):
    pattern = HEX8 if size == 8 else HEX16
    if not pattern.fullmatch(value):
        raise DimensionsError(context + ": expected %d lowercase hex digits" % size)
    return value


def _h16(value, context):
    return _hex(value, 16, context)


def _h8(value, context):
    return _hex(value, 8, context)


def _text(value, context):
    if not value or len(value) > 200 or any(ord(ch) < 32 or ord(ch) > 126 or ch in "=;" for ch in value):
        raise DimensionsError(context + ": malformed text")
    return value


def _coords(value, context):
    parts = value.split(",")
    if len(parts) != 3:
        raise DimensionsError(context + ": expected x,y,z")
    return tuple(_int(part, context) for part in parts)


def _fields(payload, context, trailing=None):
    """Parse ordered key=value payload. `trailing` key (events=/cells=) takes the rest verbatim."""
    if trailing is not None and (";" + trailing + "=") in payload:
        head, tail = payload.split(";" + trailing + "=", 1)
        items = head.split(";") if head else []
        items.append(trailing + "=" + tail)
    elif payload.startswith((trailing + "=") if trailing else "\0"):
        items = [payload]
    else:
        items = payload.split(";") if payload else []
    fields = []
    for part in items:
        if "=" not in part:
            raise DimensionsError(context + ": malformed payload field")
        key, value = part.split("=", 1)
        if not key or key in [name for name, _ in fields]:
            raise DimensionsError(context + ": duplicate/empty payload key")
        fields.append((key, value))
    return fields


def _check_spec(spec, fields, context):
    names = [name for name, _ in spec]
    if [name for name, _ in fields] != names:
        raise DimensionsError(context + ": payload fields differ: %r != %r" % ([n for n, _ in fields], names))
    values = {}
    for (name, value), (_, check) in zip(fields, spec):
        values[name] = check(value, context + " " + name)
    return values


def _enum(*allowed):
    def check(value, context):
        if value not in allowed:
            raise DimensionsError(context + ": value outside domain")
        return value
    return check


def _any(value, context):
    return value


def _triple_f64(value, context):
    parts = value.split(",")
    if len(parts) != 3:
        raise DimensionsError(context + ": expected three f64 bits")
    for part in parts:
        _h16(part, context)
    return value


def parse_params(text, context):
    values = {}
    for part in text.split(";"):
        if "=" not in part:
            raise DimensionsError(context + ": malformed params")
        key, value = part.split("=", 1)
        if key in values:
            raise DimensionsError(context + ": duplicate params key")
        values[key] = value
    return values


def parse_input(data):
    rows = lines(data, "dimensions input")
    if not rows or rows[0] != INPUT_HEADER:
        raise DimensionsError("dimensions input header mismatch")
    cases = []
    seen = set()
    for number, row in enumerate(rows[1:], 2):
        parts = row.split("\t")
        context = "input row %d" % number
        if len(parts) != 6:
            raise DimensionsError(context + ": wrong column count")
        if not CASE_ID.fullmatch(parts[0]) or parts[0] in seen:
            raise DimensionsError(context + ": invalid ID or duplicate")
        seen.add(parts[0])
        if parts[1] not in ("portal", "transport", "weather-multi"):
            raise DimensionsError(context + ": unknown oracle")
        ticks = decimal(parts[3], 0, MAX_TICKS, context)
        seed = decimal(parts[4], -(1 << 63), (1 << 63) - 1, context)
        params = parse_params(parts[5], context)
        cases.append(Case(parts[0], parts[1], parts[2], ticks, seed, parts[5]))
        _validate_case_params(cases[-1], params, context)
    if not cases:
        raise DimensionsError("dimensions input contains no cases")
    return cases


def _validate_case_params(case, params, context):
    if case.oracle == "portal" and case.scenario == "portal-ye":
        if set(params) != {"axis", "mutation", "frame", "fire", "click", "item"}:
            raise DimensionsError(context + ": portal-ye params differ")
        if params["axis"] not in ("x", "z") or params["item"] != "259":
            raise DimensionsError(context + ": portal-ye axis/item")
        _coords(params["frame"], context); _coords(params["fire"], context)
        _coords(params["click"].rsplit(",", 1)[0], context)
    elif case.oracle == "portal" and case.scenario in ("portal-direct-ak", "portal-destroy"):
        if set(params) != {"axis", "mutation", "frame", "fire", "item"} or params["item"] != "-":
            raise DimensionsError(context + ": direct/destroy params differ")
    elif case.oracle == "portal" and case.scenario == "portal-contact":
        if set(params) != {"cell", "z_before", "a_before"}:
            raise DimensionsError(context + ": contact params differ")
        _coords(params["cell"], context); _int(params["z_before"], context); _bool(params["a_before"], context)
    elif case.oracle == "portal" and case.scenario in ("travel-existing", "travel-create"):
        if set(params) != {"from_dim", "to_dim", "from", "method"}:
            raise DimensionsError(context + ": travel params differ")
        if params["from_dim"] not in ("0", "-1") or params["to_dim"] not in ("0", "-1"):
            raise DimensionsError(context + ": travel dims")
        if params["from_dim"] == params["to_dim"]:
            raise DimensionsError(context + ": travel must change dimension")
        for part in params["from"].split(","):
            float(part)
    elif case.oracle == "transport" and case.scenario == "boat":
        if set(params) != {"water", "rider", "pos", "motion", "rider_motion"}:
            raise DimensionsError(context + ": boat params differ")
        if params["water"] not in ("dry", "partial", "full"):
            raise DimensionsError(context + ": boat water")
        _bool(params["rider"], context)
    elif case.oracle == "transport" and case.scenario == "boat-damage":
        if set(params) != {"amount", "pos"} or params["amount"] != "5":
            raise DimensionsError(context + ": boat-damage params differ")
    elif case.oracle == "transport" and case.scenario == "minecart":
        if set(params) != {"rail", "meta", "axis", "pos", "motion", "type"}:
            raise DimensionsError(context + ": minecart params differ")
        if params["rail"] != "66" or params["type"] != "0":
            raise DimensionsError(context + ": minecart rail/type fixed by card")
    elif case.oracle == "transport" and case.scenario == "minecart-mount":
        if set(params) != {"type", "pos"} or params["type"] != "0":
            raise DimensionsError(context + ": minecart-mount params differ")
    elif case.oracle == "weather-multi":
        if set(params) != {"rain", "rain_time", "thunder", "thunder_time", "rain_intensity",
                           "thunder_intensity", "flash", "no_weather"}:
            raise DimensionsError(context + ": weather-multi params differ")
        _bool(params["rain"], context); _bool(params["thunder"], context); _bool(params["no_weather"], context)
    else:
        raise DimensionsError(context + ": unknown scenario %s/%s" % (case.oracle, case.scenario))


def _tokens(text, context):
    if text == "-":
        return []
    tokens = []
    for token in text.split(","):
        match = re.fullmatch(r"([A-Za-z]+)\(([^()]*)\)", token)
        if not match:
            raise DimensionsError(context + ": malformed event token %r" % token[:60])
        tokens.append((match.group(1), match.group(2)))
    return tokens


def _cells(text, context):
    result = {}
    if text == "-":
        return result
    for entry in text.split("|"):
        coord, sep, ident = entry.partition("=")
        if not sep:
            raise DimensionsError(context + ": malformed cell")
        result[_coords(coord, context)] = _int(ident, context)
    return result


def _queue(text, context):
    if text == "-":
        return []
    entries = []
    for entry in text.split("|"):
        parts = entry.split(",")
        if len(parts) != 5:
            raise DimensionsError(context + ": malformed queue entry")
        entries.append(tuple(_int(part, context) for part in parts))
    return entries


PORTAL_YE_BEGIN = (("scenario", _any), ("axis", _enum("x", "z")), ("mutation", _text), ("dim", _int),
                   ("seed", _int), ("frame", _coords), ("fire", _coords), ("click", _any), ("item", _int))
PORTAL_DIRECT_BEGIN = (("scenario", _any), ("axis", _enum("x", "z")), ("mutation", _text), ("dim", _int),
                       ("seed", _int), ("frame", _coords), ("fire", _coords), ("item", _any))
PORTAL_YE_STATE = (("result", _bool), ("fire_cell", _int), ("portal_count", _nonneg), ("queue", _any),
                   ("flint_count", _int), ("flint_damage", _int), ("o", _bool), ("cells", _any))
PORTAL_DESTROY_STATE = PORTAL_YE_STATE[:-1] + (("activated", _bool), ("after_break", _int), ("cells", _any))
CONTACT_BEGIN = (("scenario", _any), ("cell", _coords), ("z_before", _int), ("a_before", _bool), ("method", _any))
CONTACT_STATE = (("z_before", _int), ("z_after", _int), ("a_before", _bool), ("a_after", _bool),
                 ("riding", _bool), ("ridden", _bool))
TRAVEL_BEGIN = (("scenario", _any), ("method", _any), ("from_dim", _int), ("to_dim", _int), ("seed", _int),
                ("scale_source", _any), ("scale_operation", _any), ("from_x", _h16), ("from_y", _h16),
                ("from_z", _h16), ("scaled_x", _h16), ("scaled_y", _h16), ("scaled_z", _h16),
                ("yaw", _h8), ("pitch_before", _h8), ("src_provider", _text), ("dst_provider", _text),
                ("src_ei", _any))
TRAVEL_EXISTING_BEGIN = TRAVEL_BEGIN + (("dst_frame", _any),)
TRAVEL_CREATE_BEGIN = TRAVEL_BEGIN + (("floor_y", _any),)
TRAVEL_EXISTING_STATE = (("found", _bool), ("search_radius", _nonneg), ("pos_x", _h16), ("pos_y", _h16),
                         ("pos_z", _h16), ("yaw", _h8), ("pitch", _h8), ("motion_x", _h16), ("motion_y", _h16),
                         ("motion_z", _h16), ("dest_provider", _text), ("ei_equal", _bool), ("dst_ei", _any))
TRAVEL_CREATE_STATE = (("found_before", _bool), ("created", _bool), ("found_after", _bool),
                       ("search_radius_b", _nonneg), ("search_radius_c", _nonneg), ("pos_x", _h16),
                       ("pos_y", _h16), ("pos_z", _h16), ("yaw", _h8), ("pitch", _h8), ("motion_x", _h16),
                       ("motion_y", _h16), ("motion_z", _h16), ("dest_provider", _text), ("ei_equal", _bool),
                       ("dst_ei", _any))

BOAT_BEGIN = (("scenario", _any), ("water", _enum("dry", "partial", "full")), ("rider", _bool),
              ("mounted", _bool), ("seed", _int), ("ticks", _nonneg), ("pos", _triple_f64),
              ("motion", _triple_f64), ("yaw", _h8), ("rider_motion", _any))
BOAT_TICK = (("tick", _nonneg), ("pos_x", _h16), ("pos_y", _h16), ("pos_z", _h16), ("motion_x", _h16),
             ("motion_y", _h16), ("motion_z", _h16), ("yaw", _h8), ("pitch", _h8), ("on_ground", _bool),
             ("in_water", _bool), ("events", _any))
BOAT_STATE = (("pos_x", _h16), ("pos_y", _h16), ("pos_z", _h16), ("motion_x", _h16), ("motion_y", _h16),
              ("motion_z", _h16), ("bbox", _any), ("damage", _nonneg), ("dead", _bool),
              ("rider_present", _bool), ("rider_motion", _any))
DAMAGE_BEGIN = (("scenario", _any), ("seed", _int), ("ticks", _nonneg), ("amount", _nonneg),
                ("mounted", _bool), ("pos", _triple_f64))
DROP_ROW = (("idx", _nonneg), ("item_id", _nonneg), ("count", _nonneg), ("damage", _nonneg), ("class", _text))
DAMAGE_STATE = (("result", _bool), ("damage", _nonneg), ("timer_b", _int), ("timer_c", _int),
                ("dead", _bool), ("rider_present", _bool), ("rider_riding", _bool), ("drops", _nonneg))
CART_BEGIN = (("scenario", _any), ("rail", _nonneg), ("meta", _nonneg), ("axis", _any), ("seed", _int),
              ("ticks", _nonneg), ("type", _nonneg), ("pos", _triple_f64), ("motion", _triple_f64))
CART_TICK = (("tick", _nonneg), ("pos_x", _h16), ("pos_y", _h16), ("pos_z", _h16), ("motion_x", _h16),
             ("motion_y", _h16), ("motion_z", _h16), ("yaw", _h8), ("pitch", _h8), ("block", _coords),
             ("rail_id", _nonneg), ("rail_meta", _nonneg), ("events", _any))
CART_STATE = (("pos_x", _h16), ("pos_y", _h16), ("pos_z", _h16), ("motion_x", _h16), ("motion_y", _h16),
              ("motion_z", _h16), ("type", _nonneg), ("damage", _nonneg), ("rider_present", _bool))
MOUNT_BEGIN = (("scenario", _any), ("seed", _int), ("ticks", _nonneg), ("type", _nonneg), ("pos", _triple_f64))
MOUNT_STATE = (("result", _bool), ("rider_present", _bool), ("rider_riding", _bool), ("rider_class", _text),
               ("rider_pos", _triple_f64), ("cart_pos", _triple_f64))


def _parse_rows(data, prefix, cases, prefix_label):
    rows = lines(data, prefix_label + " native")
    if len(rows) < 2 or rows[0] != prefix:
        raise DimensionsError(prefix_label + " native prefix mismatch")
    if rows[1] != ROW_HEADER:
        raise DimensionsError(prefix_label + " native header mismatch")
    body = rows[2:]
    parsed = {}
    position = 0
    for case in cases:
        entries = []
        expected = 0
        while True:
            if position >= len(body):
                raise DimensionsError("native rows end before case " + case.id)
            parts = body[position].split("\t")
            context = "native row %d" % (position + 3)
            if len(parts) != 4 or parts[0] != case.id:
                raise DimensionsError(context + ": case/arity order mismatch")
            if parts[1] != str(expected):
                raise DimensionsError(context + ": sequence mismatch")
            entries.append((parts[2], parts[3], context))
            position += 1
            expected += 1
            if parts[2] == "state":
                break
            if expected > 1000:
                raise DimensionsError(context + ": case exceeds 1000 rows")
        parsed[case.id] = entries
    if position != len(body):
        raise DimensionsError(prefix_label + " native rows contain extra records")
    return parsed


def _spec_for(case, kind):
    if case.scenario == "portal-ye":
        return {"case_begin": PORTAL_YE_BEGIN, "events": None, "state": PORTAL_YE_STATE}[kind]
    if case.scenario == "portal-direct-ak":
        return {"case_begin": PORTAL_DIRECT_BEGIN, "events": None, "state": PORTAL_YE_STATE}[kind]
    if case.scenario == "portal-destroy":
        return {"case_begin": PORTAL_DIRECT_BEGIN, "events": None, "state": PORTAL_DESTROY_STATE}[kind]
    if case.scenario == "portal-contact":
        return {"case_begin": CONTACT_BEGIN, "events": None, "state": CONTACT_STATE}[kind]
    if case.scenario == "travel-existing":
        return {"case_begin": TRAVEL_EXISTING_BEGIN, "events": None, "state": TRAVEL_EXISTING_STATE}[kind]
    if case.scenario == "travel-create":
        return {"case_begin": TRAVEL_CREATE_BEGIN, "events": None, "state": TRAVEL_CREATE_STATE}[kind]
    if case.scenario == "boat":
        return {"case_begin": BOAT_BEGIN, "tick": BOAT_TICK, "state": BOAT_STATE}.get(kind)
    if case.scenario == "boat-damage":
        return {"case_begin": DAMAGE_BEGIN, "events": None, "drop": DROP_ROW, "state": DAMAGE_STATE}.get(kind)
    if case.scenario == "minecart":
        return {"case_begin": CART_BEGIN, "tick": CART_TICK, "state": CART_STATE}.get(kind)
    if case.scenario == "minecart-mount":
        return {"case_begin": MOUNT_BEGIN, "events": None, "state": MOUNT_STATE}[kind]
    raise DimensionsError("unknown scenario " + case.scenario)


def _validate_entries(case, entries):
    out = []
    kinds = [kind for kind, _, _ in entries]
    if kinds[0] != "case_begin" or kinds[-1] != "state" or kinds.count("state") != 1:
        raise DimensionsError(case.id + ": must begin with case_begin and end with one state")
    for kind, payload, context in entries:
        spec = _spec_for(case, kind)
        trailing = "events" if kind in ("events", "tick") else ("cells" if kind == "state" and "cells=" in payload else None)
        if spec is None:
            if kind != "events":
                raise DimensionsError(context + ": unexpected kind " + kind)
            values = _check_spec((("events", _any),), _fields(payload, context, trailing), context)
        else:
            values = _check_spec(spec, _fields(payload, context, trailing), context)
        if kind == "events":
            if set(values) != {"events"}:
                raise DimensionsError(context + ": events row must carry only events=")
            values["tokens"] = _tokens(values["events"], context)
        if kind == "tick":
            values["tokens"] = _tokens(values["events"], context)
        if "cells" in values:
            values["cells"] = _cells(values["cells"], context)
        if "queue" in values:
            values["queue"] = _queue(values["queue"], context)
        out.append((kind, values))
    return out


def _f64bits(value):
    return struct.pack(">d", value).hex()


def _f64val(hextext):
    return struct.unpack(">d", bytes.fromhex(hextext))[0]


def _f32val(hextext):
    return struct.unpack(">f", bytes.fromhex(hextext))[0]


def _portal_expected_tokens(case, params):
    params = parse_params(case.params, "")
    frame = _coords(params["frame"], "expected")
    fire = _coords(params["fire"], "expected")
    axis = params["axis"]
    x0, y0, z0 = frame
    seq = []
    if case.scenario == "portal-ye":
        seq.append(("sound-name",))
        seq.append(("set", fire, 51, "false"))
        seq.append(("onAdded", fire, 51, None))
    if case.scenario in ("portal-ye", "portal-direct-ak", "portal-destroy"):
        cells = []
        for i in range(2):
            for j in range(3):
                cells.append((x0 + 1 + i, y0 + 1 + j, z0) if axis == "x" else (x0, y0 + 1 + j, z0 + 1 + i))
        for index, cell in enumerate(cells):
            seq.append(("set", cell, 90, "true"))
            if index == 0:
                seq.append(("onRemoved", fire, 51, None))
            seq.append(("onAdded", cell, 90, None))
    return seq


def _portal_semantics(case, entries):
    kinds = [kind for kind, _ in entries]
    by = {}
    tokens = []
    for kind, values in entries:
        by.setdefault(kind, []).append(values)
        if "tokens" in values:
            tokens = values["tokens"]
    state = by["state"][0]
    params = parse_params(case.params, "")
    if case.scenario in ("portal-ye", "portal-direct-ak"):
        mutation = params.get("mutation", "none")
        begin = by["case_begin"][0]
        if begin["seed"] != case.seed:
            raise DimensionsError(case.id + ": seed differs from input")
        successful = mutation in ("none", "missing-geometric-corner")
        if successful:
            if state["result"] is not True or state["portal_count"] != 6 or state["fire_cell"] != 90 or state["o"] is not False:
                raise DimensionsError(case.id + ": successful activation state differs")
            if state["queue"] != []:
                raise DimensionsError(case.id + ": successful activation left a queue")
            expected = _portal_expected_tokens(case, params)
            actual = []
            for name, args in tokens:
                parts = args.split(";")
                if name == "sound":
                    actual.append(("sound-name",))
                elif name in ("set",):
                    actual.append(("set", tuple(int(p) for p in parts[:3]), int(parts[3]), parts[4].split("=", 1)[1]))
                elif name in ("onAdded", "onRemoved"):
                    actual.append((name, tuple(int(p) for p in parts[:3]), int(parts[3]), None))
                else:
                    raise DimensionsError(case.id + ": unexpected token " + name)
            if actual != expected:
                raise DimensionsError(case.id + ": activation event order differs from card sequence")
            if case.scenario == "portal-ye" and (state["flint_count"] != 1 or state["flint_damage"] != 1):
                raise DimensionsError(case.id + ": flint consumption differs")
        else:
            if state["portal_count"] != 0:
                raise DimensionsError(case.id + ": invalid frame created a portal")
            if any(name == "set" and args.split(";")[3] == "90" for name, args in tokens):
                raise DimensionsError(case.id + ": invalid frame set a portal cell")
            if mutation == "missing-bottom":
                if state["fire_cell"] != 0:
                    raise DimensionsError(case.id + ": missing-bottom must remove the fire")
            elif state["fire_cell"] != 51:
                raise DimensionsError(case.id + ": invalid frame must leave the placed fire cell")
            if state["queue"] != []:
                raise DimensionsError(case.id + ": one-chunk world must not schedule past its loaded check")
    elif case.scenario == "portal-destroy":
        if state.get("activated") is not True or state["after_break"] != 0:
            raise DimensionsError(case.id + ": destroy setup differs")
        if state["portal_count"] != 5 or state["fire_cell"] != 0:
            raise DimensionsError(case.id + ": ak.b must remove exactly the broken portal cell")
        sets = [(tuple(int(p) for p in a.split(";")[:3]), a.split(";")[3]) for n, a in tokens if n == "set"]
        if sets[-2:] != [((4, 65, 8), "0"), ((5, 65, 8), "0")]:
            raise DimensionsError(case.id + ": destroy event tail differs")
    elif case.scenario == "portal-contact":
        z_before = int(params["z_before"])
        if state["z_before"] != z_before or state["riding"] or state["ridden"]:
            raise DimensionsError(case.id + ": contact inputs differ")
        if z_before > 0:
            if state["z_after"] != 10 or state["a_after"] is not False:
                raise DimensionsError(case.id + ": gs.S positive branch differs")
        else:
            if state["z_after"] != z_before or state["a_after"] is not True:
                raise DimensionsError(case.id + ": gs.S non-positive branch differs")
    elif case.scenario in ("travel-existing", "travel-create"):
        begin = by["case_begin"][0]
        if begin["scale_source"] != "bytecode:Minecraft.m-not-executed":
            raise DimensionsError(case.id + ": scale must be marked bytecode-derived, not executed")
        from_values = [float(part) for part in params["from"].split(",")]
        if [begin["from_x"], begin["from_y"], begin["from_z"]] != [_f64bits(v) for v in from_values]:
            raise DimensionsError(case.id + ": from-pos bits differ from input")
        if int(params["to_dim"]) == -1:
            expected_scaled = [_f64bits(from_values[0] / 8.0), _f64bits(from_values[1]), _f64bits(from_values[2] / 8.0)]
            provider = "wd"
        else:
            expected_scaled = [_f64bits(from_values[0] * 8.0), _f64bits(from_values[1]), _f64bits(from_values[2] * 8.0)]
            provider = "rh"
        if [begin["scaled_x"], begin["scaled_y"], begin["scaled_z"]] != expected_scaled:
            raise DimensionsError(case.id + ": scaled-pos bits differ")
        if state["pitch"] != "00000000" or state["yaw"] != begin["yaw"]:
            raise DimensionsError(case.id + ": yaw must be preserved and pitch zeroed")
        if state["motion_x"] != _f64bits(0.0) or state["motion_y"] != _f64bits(0.0) or state["motion_z"] != _f64bits(0.0):
            raise DimensionsError(case.id + ": teleporter must zero motion")
        if state["dest_provider"] != provider or state["ei_equal"] is not True:
            raise DimensionsError(case.id + ": destination provider / ei copy differs")
        src_ei = dict(part.split("=", 1) for part in begin["src_ei"].split("|"))
        dst_ei = dict(part.split("=", 1) for part in state["dst_ei"].split("|"))
        if src_ei != dst_ei:
            raise DimensionsError(case.id + ": ei fields differ after fd(fd,xa) copy")
        if case.scenario == "travel-existing":
            if state["found"] is not True or state["search_radius"] != 128:
                raise DimensionsError(case.id + ": ur.b radius-128 search must find the existing portal")
        else:
            if state["found_before"] is not False or state["created"] is not True or state["found_after"] is not True:
                raise DimensionsError(case.id + ": ur.b/ur.c/ur.b sequence differs")
            if state["search_radius_b"] != 128 or state["search_radius_c"] != 16:
                raise DimensionsError(case.id + ": ur.b/ur.c radii differ")
            set_tokens = [a for n, a in tokens if n == "set"]
            if len(set_tokens) != 80:
                raise DimensionsError(case.id + ": ur.c must fill the frame in four 20-cell passes")


def _transport_semantics(case, entries):
    kinds = [kind for kind, _ in entries]
    by = {}
    for kind, values in entries:
        by.setdefault(kind, []).append(values)
    state = by["state"][0]
    params = parse_params(case.params, "")
    if case.scenario == "boat":
        ticks = by.get("tick", [])
        if [t["tick"] for t in ticks] != list(range(1, case.ticks + 1)) or len(ticks) != case.ticks:
            raise DimensionsError(case.id + ": tick rows differ from input")
        if state["pos_x"] != ticks[-1]["pos_x"] or state["motion_x"] != ticks[-1]["motion_x"]:
            raise DimensionsError(case.id + ": state differs from last tick")
        if params["water"] == "dry" and ticks[-1]["on_ground"] is not True:
            raise DimensionsError(case.id + ": dry boat must land on stone within 5 ticks")
        if params["water"] == "full" and ticks[-1]["in_water"] is not True:
            raise DimensionsError(case.id + ": full-water boat must be in water")
        if state["damage"] != 0 or state["dead"] is not False:
            raise DimensionsError(case.id + ": undamaged boat state differs")
        if bool(params["rider"] == "true") != state["rider_present"]:
            raise DimensionsError(case.id + ": rider presence differs")
    elif case.scenario == "boat-damage":
        drops = by.get("drop", [])
        got = [(d["item_id"], d["count"], d["damage"]) for d in drops]
        if got != [(5, 1, 0), (5, 1, 0), (5, 1, 0), (280, 1, 0), (280, 1, 0)]:
            raise DimensionsError(case.id + ": native drops must be 3x wood(5) + 2x stick(280)")
        if state["result"] is not True or state["damage"] != 50 or state["dead"] is not True or state["drops"] != 5:
            raise DimensionsError(case.id + ": damage>40 state differs")
        if state["rider_present"] or state["rider_riding"]:
            raise DimensionsError(case.id + ": broken boat must eject its rider")
    elif case.scenario == "minecart":
        ticks = by.get("tick", [])
        if [t["tick"] for t in ticks] != list(range(1, case.ticks + 1)):
            raise DimensionsError(case.id + ": minecart tick rows differ")
        xs = [_f64val(t["pos_x"]) for t in ticks]
        if not all(xs[i] < xs[i + 1] for i in range(len(xs) - 1)):
            raise DimensionsError(case.id + ": minecart must move along +X on rail meta 1")
        if any(t["pos_z"] != _f64bits(8.5) or t["rail_id"] != 66 or t["rail_meta"] != 1 for t in ticks):
            raise DimensionsError(case.id + ": minecart must stay on the straight X rail")
        if state["type"] != 0:
            raise DimensionsError(case.id + ": only minecart type 0 is in scope")
    elif case.scenario == "minecart-mount":
        if state["result"] is not True or not state["rider_present"] or not state["rider_riding"]:
            raise DimensionsError(case.id + ": yl.a(gs) type-0 mount differs")
        if state["rider_class"] != "yl":
            raise DimensionsError(case.id + ": rider must ride the minecart")


def parse_portal_native(data, cases):
    parsed_raw = _parse_rows(data, PORTAL_PREFIX, cases, "portal")
    parsed = {}
    for case in cases:
        entries = _validate_entries(case, parsed_raw[case.id])
        _portal_semantics(case, entries)
        parsed[case.id] = entries
    return parsed


def parse_transport_native(data, cases):
    parsed_raw = _parse_rows(data, TRANSPORT_PREFIX, cases, "transport")
    parsed = {}
    for idx, case in enumerate(cases):
        entries = _validate_entries(case, parsed_raw[case.id])
        _transport_semantics(case, entries)
        if case.scenario == "boat":
            # rider must change the native tick trajectory versus the no-rider twin
            ticks = [v for k, v in entries if k == "tick"]
            if case.id.endswith("-rider"):
                twin_id = case.id[:-len("-rider")] + "-norider"
                twin = parsed[twin_id]
                twin_ticks = [v for k, v in twin if k == "tick"]
                if ticks[0]["motion_x"] == twin_ticks[0]["motion_x"] and ticks[0]["pos_x"] == twin_ticks[0]["pos_x"]:
                    raise DimensionsError(case.id + ": rider had no native effect on tick 1")
        parsed[case.id] = entries
    return parsed


WEATHER_MULTI_HEADER = ("#case\ttick\tend_raining\tend_rain_time\tend_thundering\tend_thunder_time"
                        "\tno_weather\tseed\tend_flash_time\tprev_rain_intensity_bits\tcurr_rain_intensity_bits"
                        "\tprev_thunder_intensity_bits\tcurr_thunder_intensity_bits\tnext_rng_last_tick_only")


def weather_multi_prefix():
    parts = ["#WEATHER_MULTI\t1\tjar=" + JAR_SHA]
    parts += ["%s=%s" % (name, CLASS_HASHES[name]) for name in WEATHER_MULTI_CLASSES]
    return "\t".join(parts)


def parse_weather_multi(data, cases):
    rows = lines(data, "weather-multi native")
    if len(rows) < 2 or rows[0] != weather_multi_prefix():
        raise DimensionsError("weather-multi prefix/class hashes mismatch")
    if rows[1] != WEATHER_MULTI_HEADER:
        raise DimensionsError("weather-multi header mismatch")
    body = rows[2:]
    if len(body) != len(cases) * 3:
        raise DimensionsError("weather-multi row count differs (3 per case)")
    parsed = {}
    by_id = {case.id: case for case in cases}
    order = [case.id for case in cases]
    for index, row in enumerate(body):
        case_id = order[index // 3]
        case = by_id[case_id]
        tick = index % 3 + 1
        parts = row.split("\t")
        context = "weather-multi row %d" % (index + 3)
        if len(parts) != 14 or parts[0] != case_id or parts[1] != str(tick):
            raise DimensionsError(context + ": case/tick order mismatch")
        params = parse_params(case.params, context)
        def bits(text):
            # WeatherNativeOracle prints raw float bits as a signed Java int decimal.
            value = decimal(text, -(1 << 31), (1 << 31) - 1, context)
            return "%08x" % (value & 0xffffffff)

        values = {
            "raining": _bool(parts[2], context), "rain_time": _int(parts[3], context),
            "thundering": _bool(parts[4], context), "thunder_time": _int(parts[5], context),
            "no_weather": _bool(parts[6], context), "seed": _int(parts[7], context),
            "flash": _int(parts[8], context), "prev_rain": bits(parts[9]),
            "curr_rain": bits(parts[10]), "prev_thunder": bits(parts[11]),
            "curr_thunder": bits(parts[12]), "next_rng": _int(parts[13], context),
        }
        if values["seed"] != case.seed or values["no_weather"] != (params["no_weather"] == "true"):
            raise DimensionsError(context + ": seed/no_weather differ from input")
        if tick < 3 and values["next_rng"] != 0:
            raise DimensionsError(context + ": next_rng is only recorded on the last tick")
        parsed.setdefault(case_id, []).append(values)
    for case in cases:
        rows_for = parsed[case.id]
        params = parse_params(case.params, "")
        if case.id == "mw-rain-cross":
            if rows_for[0]["raining"] is not True or rows_for[0]["rain_time"] != 0:
                raise DimensionsError(case.id + ": rain timer must cross on tick 1")
            if rows_for[1]["rain_time"] <= 0 or rows_for[2]["rain_time"] != rows_for[1]["rain_time"] - 1:
                raise DimensionsError(case.id + ": rain timer must reset then decrement on the shared RNG")
        elif case.id == "mw-thunder-cross":
            if rows_for[0]["thundering"] is not True or rows_for[0]["thunder_time"] != 0 or rows_for[0]["flash"] != 1:
                raise DimensionsError(case.id + ": thunder timer/flash must cross on tick 1")
            if rows_for[1]["thunder_time"] <= 0 or rows_for[2]["thunder_time"] != rows_for[1]["thunder_time"] - 1:
                raise DimensionsError(case.id + ": thunder timer must reset then decrement on the shared RNG")
        elif case.id == "mw-no-cross":
            if [r["rain_time"] for r in rows_for] != [49, 48, 47] or [r["thunder_time"] for r in rows_for] != [59, 58, 57]:
                raise DimensionsError(case.id + ": no-cross timers must decrement by one per tick")
            rains = [_f32val(r["curr_rain"]) for r in rows_for]
            thunders = [_f32val(r["curr_thunder"]) for r in rows_for]
            if not (rains[0] < rains[1] < rains[2] and thunders[0] < thunders[1] < thunders[2]):
                raise DimensionsError(case.id + ": intensities must drift up on the shared sequence")
        elif case.id == "mw-nether-no-weather":
            for r in rows_for:
                if (r["rain_time"], r["thunder_time"], r["raining"], r["thundering"], r["flash"]) != (1, 1, False, False, 2):
                    raise DimensionsError(case.id + ": nether fd.m must leave the sequence unchanged")
                if r["prev_rain"] != "00000000" or r["curr_rain"] != "3e4ccccd" or r["prev_thunder"] != "00000000" or r["curr_thunder"] != "3f7d70a4":
                    raise DimensionsError(case.id + ": nether intensities/RNG must be untouched")
            if rows_for[2]["next_rng"] == 0:
                raise DimensionsError(case.id + ": nether next_rng must still be recorded once")
    return parsed


# --------------------------------------------------------------------- audit

PORTAL_AUDIT_HEADER = "DIMENSIONS_PORTAL_NATIVE_AUDIT\t1"
TRANSPORT_AUDIT_HEADER = "DIMENSIONS_TRANSPORT_NATIVE_AUDIT\t1"
PORTAL_COUNTERS = ("ak_a_calls", "ak_b_calls", "ak_contact_calls", "ye_calls", "ur_a_calls", "ur_b_calls",
                   "ur_c_calls", "set_calls", "sound_calls", "particle_calls")
TRANSPORT_COUNTERS = ("boat_ticks", "cart_ticks", "boat_damage_calls", "cart_interact_calls",
                      "boat_mount_calls", "drop_count", "set_calls", "sound_calls", "particle_calls")
COMMON_COUNTERS = ("fd_copy_constructors", "synthetic_fd_allocations", "synthetic_fd_ctor_calls",
                   "save_api_calls", "player_allocations", "guard_classes")


def audit_fields(raw, header):
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as error:
        raise DimensionsError("native audit must be ASCII") from error
    if not text.endswith("\n"):
        raise DimensionsError("native audit requires final LF")
    rows = text[:-1].split("\n")
    if len(rows) != 1 or not rows[0].startswith(header + "\t"):
        raise DimensionsError("native audit header missing or malformed")
    fields = {}
    for item in rows[0].split("\t")[2:]:
        if "=" not in item:
            raise DimensionsError("malformed native audit field: " + item[:60])
        key, value = item.split("=", 1)
        if key in fields or not key:
            raise DimensionsError("duplicate/empty native audit field: " + key)
        fields[key] = value
    return fields


def normalize_audit(raw):
    return re.sub(rb"code_source=[^\t\n]+", b"code_source=<configured-original-jar>", raw)


def audit_bytes(text):
    return text.encode("ascii") + b"\n"


def _audit_classes(audit):
    classes = {}
    for item in audit["classes"].rstrip(",").split(","):
        name, value = item.split(":", 1)
        classes[name] = value
    return classes


def validate_audit(audit, jar, output, oracle):
    header = PORTAL_AUDIT_HEADER if oracle == "portal" else TRANSPORT_AUDIT_HEADER
    counters = COMMON_COUNTERS + (PORTAL_COUNTERS if oracle == "portal" else TRANSPORT_COUNTERS)
    for key in ("jar", "jar_size", "code_source", "java_runtime", "java_vendor", "platform", "classes",
                "method_descriptors", "fd_copy_constructors", "synthetic_fd_allocations",
                "synthetic_fd_ctor_calls", "save_access", "save_api_calls") + counters + (
                "bootstrap_bytes", "bootstrap_sha", "bootstrap_base64", "output_sha256"):
        if key not in audit:
            raise DimensionsError("native audit field missing: " + key)
    if audit["jar"] != JAR_SHA or audit["jar_size"] != str(Path(jar).stat().st_size):
        raise DimensionsError("native audit JAR identity differs")
    if _audit_classes(audit) != CLASS_HASHES:
        raise DimensionsError("native class hashes differ from pinned JAR entries")
    if int(audit["guard_classes"]) != len(CLASS_HASHES):
        raise DimensionsError("guarded class count differs")
    if audit["synthetic_fd_ctor_calls"] != "0" or audit["save_access"] != "false" or audit["save_api_calls"] != "0":
        raise DimensionsError("forbidden native world constructor or save access")
    if int(audit["fd_copy_constructors"]) <= 0 or int(audit["synthetic_fd_allocations"]) <= 0:
        raise DimensionsError("real fd(fd,xa) copy-constructor evidence missing")
    if audit["output_sha256"] != sha256(output):
        raise DimensionsError("native audit output hash differs from TSV")
    if not audit["bootstrap_base64"] or not SHA.fullmatch(audit["bootstrap_sha"]):
        raise DimensionsError("bootstrap evidence malformed")
    bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    if len(bootstrap) != int(audit["bootstrap_bytes"]) or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise DimensionsError("bootstrap capture differs")
    for key in counters:
        decimal(audit[key], -(1 << 31), (1 << 31) - 1, "audit " + key)
    if oracle == "portal":
        expect = {"ye_calls": 8, "ak_a_calls": 2, "ak_b_calls": 1, "ak_contact_calls": 2,
                  "ur_a_calls": 2, "ur_b_calls": 2, "ur_c_calls": 1}
        for key, value in expect.items():
            if int(audit[key]) != value:
                raise DimensionsError("audit %s differs from pinned native call matrix" % key)
    else:
        expect = {"boat_ticks": 30, "cart_ticks": 3, "boat_damage_calls": 1, "cart_interact_calls": 1,
                  "boat_mount_calls": 4, "drop_count": 5}
        for key, value in expect.items():
            if int(audit[key]) != value:
                raise DimensionsError("audit %s differs from pinned native call matrix" % key)
    _ = header
    return audit


# --------------------------------------------------------------------- manifest / provenance

def weather_existing_hashes():
    native = ROOT / "tests/fixtures/weather_tick/native.tsv"
    query = ROOT / "tests/fixtures/weather_tick/query-native.tsv"
    return {"native.tsv": sha256(native.read_bytes()), "query-native.tsv": sha256(query.read_bytes())}


def build_manifest(jar, sources, captures):
    """captures: {portal:(out,audit_raw), transport:(...), weather:(out,None)}"""
    manifest = {
        "schema_version": 1,
        "suite": "dimensions",
        "jar_sha256": JAR_SHA,
        "jar_size": Path(jar).stat().st_size,
        "class_sha256": class_hashes(jar),
        "input_sha256": sha256(input_bytes()),
        "jvm_runs": 2,
        "outputs_identical": True,
        "oracle_source_sha256": {
            "portal": sha256(sources["portal"]),
            "transport": sha256(sources["transport"]),
            "weather": sha256(sources["weather"]),
            "light_update": sha256(sources["light_update"]),
        },
        "case_count": len(CASES),
        "case_counts": {"portal": len(PORTAL_CASES), "transport": len(TRANSPORT_CASES), "weather-multi": len(WEATHER_CASES)},
        "native_tsv_sha256": {},
        "capture_sha256": {},
        "invocation_counts": {},
        "method_descriptors": {},
        "bootstrap": {},
        "native_audit": {},
        "java_runtime": {},
        "weather_existing_fixtures": weather_existing_hashes(),
        "tsv_schema": {
            "prefix_portal": PORTAL_PREFIX,
            "prefix_transport": TRANSPORT_PREFIX,
            "prefix_weather_multi": weather_multi_prefix(),
            "header": ROW_HEADER,
            "separator": "tab",
            "line_ending": "LF",
            "payload": "ordered key=value fields joined by ';'; events/cells take the rest of the row",
            "events": "comma-separated tokens name(field;field;...) in native order",
            "cells": "x,y,z=id joined by '|'",
            "floats": "f64 raw IEEE bits as 16 lowercase hex; f32 raw bits as 8 lowercase hex",
            "booleans": "true/false",
        },
        "scale_source": "bytecode:Minecraft.m-not-executed (constants 8.0 divide/multiply in net.minecraft.client.Minecraft.m()V)",
        "limits": {"chunks_per_world": 1, "max_ticks_per_case": MAX_TICKS},
    }
    outputs = {}
    for oracle in ("portal", "transport"):
        first, second = captures[oracle]
        if first.stdout != second.stdout:
            raise DimensionsError(oracle + " JVM captures differ")
        raw_first = normalize_audit(first.stderr)
        raw_second = normalize_audit(second.stderr)
        if raw_first != raw_second:
            raise DimensionsError(oracle + " JVM audits differ")
        audit_text = raw_first.decode("ascii").rstrip("\n")
        header = PORTAL_AUDIT_HEADER if oracle == "portal" else TRANSPORT_AUDIT_HEADER
        audit = audit_fields(audit_bytes(audit_text), header)
        validate_audit(audit, jar, first.stdout, oracle)
        outputs[oracle] = first.stdout
        manifest["native_tsv_sha256"][oracle] = sha256(first.stdout)
        manifest["capture_sha256"][oracle] = [sha256(first.stdout), sha256(first.stdout)]
        manifest["audit_sha256"] = manifest.get("audit_sha256", {})
        manifest["audit_sha256"][oracle] = [sha256(raw_first), sha256(raw_second)]
        manifest["invocation_counts"][oracle] = {
            key: int(audit[key]) for key in COMMON_COUNTERS + (PORTAL_COUNTERS if oracle == "portal" else TRANSPORT_COUNTERS)}
        manifest["method_descriptors"][oracle] = audit["method_descriptors"]
        manifest["bootstrap"][oracle] = {"bytes": int(audit["bootstrap_bytes"]), "sha": audit["bootstrap_sha"],
                                         "base64": audit["bootstrap_base64"]}
        manifest["native_audit"][oracle] = audit_text
        manifest["java_runtime"][oracle] = audit["java_runtime"]
    weather_first, weather_second = captures["weather-multi"]
    if weather_first.stdout != weather_second.stdout:
        raise DimensionsError("weather-multi JVM captures differ")
    if weather_first.returncode != 0 or weather_second.returncode != 0:
        raise DimensionsError("weather-multi oracle failed: " + weather_first.stderr.decode("utf-8", "replace")[:500])
    outputs["weather-multi"] = weather_first.stdout
    manifest["native_tsv_sha256"]["weather-multi"] = sha256(weather_first.stdout)
    manifest["capture_sha256"]["weather-multi"] = [sha256(weather_first.stdout)] * 2
    manifest["java_runtime"]["weather-multi"] = weather_first.stderr.decode("utf-8", "replace").strip()
    # Re-validate all outputs strictly before pinning.
    parse_portal_native(outputs["portal"], PORTAL_CASES)
    parse_transport_native(outputs["transport"], TRANSPORT_CASES)
    parse_weather_multi(outputs["weather-multi"], WEATHER_CASES)
    manifest["row_counts"] = {
        "portal": len(outputs["portal"].decode("ascii").splitlines()) - 2,
        "transport": len(outputs["transport"].decode("ascii").splitlines()) - 2,
        "weather-multi": len(outputs["weather-multi"].decode("ascii").splitlines()) - 2,
    }
    return manifest, outputs


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def provenance_bytes(manifest):
    doc = {
        "schema_version": 1,
        "suite": "DIMENSIONS-001-C01",
        "jar_sha256": JAR_SHA,
        "jar_size": manifest["jar_size"],
        "classes": {name: {"sha256": manifest["class_sha256"][name],
                           "entry": name.replace(".", "/") + ".class"} for name in CLASS_NAMES},
        "javap_signatures": JAVAP_SIGNATURES,
        "scale": {
            "source": "net.minecraft.client.Minecraft.m()V bytecode (ldc2_w 8.0d; ddiv toward Nether, dmul toward Overworld)",
            "executed": False,
            "minecraft_class_sha256": CLASS_HASHES["net.minecraft.client.Minecraft"],
            "note": "Minecraft.m() itself is not executed (it requires the GUI client); ur.a/ur.b/ur.c and fd(fd,xa) are real calls.",
        },
        "fixtures": {
            "input.tsv": manifest["input_sha256"],
            "portal-native.tsv": manifest["native_tsv_sha256"]["portal"],
            "transport-native.tsv": manifest["native_tsv_sha256"]["transport"],
            "weather-multi-native.tsv": manifest["native_tsv_sha256"]["weather-multi"],
        },
        "oracle_sources": manifest["oracle_source_sha256"],
        "existing_weather_fixtures_unchanged": manifest["weather_existing_fixtures"],
        "limits": manifest["limits"],
        "scope_notes": [
            "xa.a(0) -> rh, xa.a(-1) -> wd; ay (1) is a factory-string provenance pin only and is never used for travel.",
            "rl/vd item-spawn methods are out of scope and never called; only fz/yl entity constructors run.",
            "Slopes, curves, powered/detector rail motion, minecart types 1-2 and inventories are out of scope.",
            "The synthetic fd subclass overrides only a(III)I, c(II)Llm, b(eq,ln)Z, f(IIII)Z plus sound/particle recorders; B=false.",
            "ak.a_ skips the four geometric frame corners in its scan loops, so a missing geometric corner still activates; that native quirk is pinned, not corrected.",
            "fd.c scheduling is gated by the 8-block loaded-chunk check; in the one-chunk world invalid fires stay planted with an empty queue (native outcome).",
        ],
    }
    return (json.dumps(doc, indent=2, sort_keys=True) + "\n").encode("ascii")


def _source_bytes():
    return {"portal": PORTAL_SOURCE.read_bytes(),
            "transport": TRANSPORT_SOURCE.read_bytes(),
            "weather": WEATHER_SOURCE.read_bytes(),
            "light_update": LIGHT_SOURCE.read_bytes()}


def validate_manifest(manifest, jar, outputs):
    required = ("schema_version", "suite", "jar_sha256", "jar_size", "class_sha256", "input_sha256",
                "jvm_runs", "outputs_identical", "oracle_source_sha256", "case_count", "case_counts",
                "native_tsv_sha256", "capture_sha256", "invocation_counts", "method_descriptors",
                "bootstrap", "native_audit", "java_runtime", "weather_existing_fixtures", "tsv_schema",
                "scale_source", "limits", "row_counts")
    missing = [key for key in required if key not in manifest]
    if missing:
        raise DimensionsError("audit manifest is missing fields: " + ", ".join(missing))
    if manifest["schema_version"] != 1 or manifest["suite"] != "dimensions":
        raise DimensionsError("unsupported audit manifest schema")
    if manifest["jar_sha256"] != JAR_SHA or sha256(Path(jar).read_bytes()) != JAR_SHA \
            or manifest["jar_size"] != Path(jar).stat().st_size:
        raise DimensionsError("audit manifest JAR identity differs")
    if manifest["class_sha256"] != class_hashes(jar):
        raise DimensionsError("audit manifest class hashes differ from pinned JAR")
    if manifest["input_sha256"] != sha256(input_bytes()) or sha256(input_bytes()) != INPUT_SHA256:
        raise DimensionsError("audit manifest input hash differs from canonical corpus")
    sources = _source_bytes()
    if manifest["oracle_source_sha256"] != {k: sha256(v) for k, v in sources.items()}:
        raise DimensionsError("audit manifest oracle source hash differs")
    if manifest["jvm_runs"] != 2 or manifest["outputs_identical"] is not True:
        raise DimensionsError("audit manifest does not prove two identical JVM runs")
    if manifest["case_count"] != len(CASES) or manifest["case_counts"] != {
            "portal": len(PORTAL_CASES), "transport": len(TRANSPORT_CASES), "weather-multi": len(WEATHER_CASES)}:
        raise DimensionsError("audit manifest case counts differ")
    if manifest["weather_existing_fixtures"] != weather_existing_hashes() \
            or manifest["weather_existing_fixtures"]["native.tsv"] != WEATHER_EXISTING_NATIVE_SHA256 \
            or manifest["weather_existing_fixtures"]["query-native.tsv"] != WEATHER_EXISTING_QUERY_SHA256:
        raise DimensionsError("existing weather fixtures changed")
    parsed = {
        "portal": parse_portal_native(outputs["portal"], PORTAL_CASES),
        "transport": parse_transport_native(outputs["transport"], TRANSPORT_CASES),
        "weather-multi": parse_weather_multi(outputs["weather-multi"], WEATHER_CASES),
    }
    for oracle in ("portal", "transport", "weather-multi"):
        if manifest["native_tsv_sha256"].get(oracle) != sha256(outputs[oracle]):
            raise DimensionsError(oracle + " manifest native hash differs from fixture")
        if manifest["capture_sha256"].get(oracle) != [sha256(outputs[oracle])] * 2:
            raise DimensionsError(oracle + " capture hashes differ")
    expected_rows = {"portal": len(outputs["portal"].decode("ascii").splitlines()) - 2,
                     "transport": len(outputs["transport"].decode("ascii").splitlines()) - 2,
                     "weather-multi": len(outputs["weather-multi"].decode("ascii").splitlines()) - 2}
    if manifest["row_counts"] != expected_rows:
        raise DimensionsError("audit manifest row counts differ")
    for oracle, header in (("portal", PORTAL_AUDIT_HEADER), ("transport", TRANSPORT_AUDIT_HEADER)):
        raw = audit_bytes(manifest["native_audit"][oracle])
        if manifest["audit_sha256"][oracle] != [sha256(raw)] * 2:
            raise DimensionsError(oracle + " audit text hash differs")
        audit = audit_fields(raw, header)
        validate_audit(audit, jar, outputs[oracle], oracle)
        if manifest["invocation_counts"][oracle] != {
                key: int(audit[key]) for key in COMMON_COUNTERS + (PORTAL_COUNTERS if oracle == "portal" else TRANSPORT_COUNTERS)}:
            raise DimensionsError(oracle + " manifest invocation counts differ")
        if manifest["bootstrap"][oracle] != {"bytes": int(audit["bootstrap_bytes"]), "sha": audit["bootstrap_sha"],
                                             "base64": audit["bootstrap_base64"]}:
            raise DimensionsError(oracle + " manifest bootstrap differs")
        if audit["java_runtime"] != manifest["java_runtime"][oracle] or audit["method_descriptors"] != manifest["method_descriptors"][oracle]:
            raise DimensionsError(oracle + " manifest audit runtime/descriptors differ")
    return parsed


def check_fixtures(root=ROOT):
    path = root / FIXTURE
    for name in ("input.tsv", "portal-native.tsv", "transport-native.tsv", "weather-multi-native.tsv", "audit.json", "provenance.json"):
        if not (path / name).is_file():
            raise DimensionsError("fixture missing: " + name)
    jar = pinned_jar(JAR)
    input_data = (path / "input.tsv").read_bytes()
    if input_data != input_bytes():
        raise DimensionsError("input.tsv differs from canonical case corpus")
    outputs = {"portal": (path / "portal-native.tsv").read_bytes(),
               "transport": (path / "transport-native.tsv").read_bytes(),
               "weather-multi": (path / "weather-multi-native.tsv").read_bytes()}
    manifest = json.loads((path / "audit.json").read_text(encoding="ascii"))
    parsed = validate_manifest(manifest, jar, outputs)
    if provenance_bytes(manifest) != (path / "provenance.json").read_bytes():
        raise DimensionsError("provenance.json differs from audit.json")
    cases = parse_input(input_data)
    if cases != list(CASES):
        raise DimensionsError("input cases differ from canonical corpus")
    check_mutations(input_data, outputs, manifest)
    return cases, outputs, manifest, parsed


def check_mutations(input_data, outputs, manifest):
    input_rows = input_data.decode("ascii").splitlines()
    changed = input_rows[1].split("\t")
    changed[4] = str(int(changed[4]) + 1)
    input_mutations = {
        "input-single-field": "\n".join([input_rows[0], "\t".join(changed)] + input_rows[2:]),
        "input-missing-case": "\n".join(input_rows[:-1]),
        "input-reordered": "\n".join([input_rows[0], input_rows[2], input_rows[1]] + input_rows[3:]),
    }
    for label, mutated in input_mutations.items():
        data = (mutated + "\n").encode("ascii")
        try:
            parse_input(data)
        except DimensionsError:
            continue
        if sha256(data) != manifest["input_sha256"]:
            continue
        raise DimensionsError("mutation was not rejected: " + label)

    specs = {
        "portal": (PORTAL_PREFIX, PORTAL_CASES, parse_portal_native),
        "transport": (TRANSPORT_PREFIX, TRANSPORT_CASES, parse_transport_native),
        "weather-multi": (weather_multi_prefix(), WEATHER_CASES, parse_weather_multi),
    }
    for oracle, (prefix, cases, parser) in specs.items():
        native = outputs[oracle]
        native_rows = native.decode("ascii").splitlines()
        body = native_rows[2:]
        first = body[0].split("\t")
        mutated_first = list(first)
        if oracle == "weather-multi":
            mutated_first[3] = str(int(mutated_first[3]) + 1)
        else:
            mutated_first[3] = mutated_first[3] + "x"
        mutations = {
            oracle + "-single-field": "\n".join(native_rows[:2] + ["\t".join(mutated_first)] + body[1:]),
            oracle + "-missing-row": "\n".join(native_rows[:-1]),
            oracle + "-extra-row": "\n".join(native_rows + [body[0]]),
            oracle + "-reordered": "\n".join(native_rows[:2] + [body[1], body[0]] + body[2:]),
        }
        for label, mutated in mutations.items():
            data = (mutated + "\n").encode("ascii")
            try:
                parser(data, cases)
            except DimensionsError:
                continue
            if sha256(data) != manifest["native_tsv_sha256"][oracle]:
                continue
            raise DimensionsError("mutation was not rejected: " + label)
    return True


# --------------------------------------------------------------------- live capture

def _compile(jar, classes, files, release8):
    javac = shutil.which("javac")
    if javac is None:
        raise DimensionsError("javac unavailable")
    command = [javac]
    if release8:
        command += ["--release", "8", "-Xlint:-options"]
    command += ["-encoding", "UTF-8", "-cp", str(jar), "-d", str(classes)] + [str(f) for f in files]
    result = subprocess.run(command, capture_output=True, check=False, timeout=180)
    if result.returncode:
        raise DimensionsError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def _run(jar, classes, main_class, extra_args, timeout):
    java = shutil.which("java")
    if java is None:
        raise DimensionsError("java unavailable")
    return subprocess.run(
        [java, "-XX:-UsePerfData", "-Xmx512m", "-cp", os.pathsep.join((str(classes), str(jar))), main_class, str(jar)] + list(extra_args),
        capture_output=True, check=False, timeout=timeout)


def live_capture(jar, timeout=180):
    jar = pinned_jar(jar)
    with tempfile.TemporaryDirectory(prefix="dimensions-native-") as directory:
        base = Path(directory)
        results = {}
        for oracle, source, main_class in (
                ("portal", PORTAL_SOURCE, "DimensionsPortalOracle"),
                ("transport", TRANSPORT_SOURCE, "DimensionsTransportOracle")):
            classes = base / oracle / "classes"
            classes.mkdir(parents=True)
            _compile(jar, classes, [source], release8=True)
            results[oracle] = (_run(jar, classes, main_class, [], timeout),
                               _run(jar, classes, main_class, [], timeout))
        weather_classes = base / "weather" / "classes"
        weather_classes.mkdir(parents=True)
        # Pre-existing Weather/LightUpdate sources use post-Java-8 APIs (Path.of, HexFormat);
        # they are compiled with the local default javac. The DIMENSIONS oracles above are --release 8.
        _compile(jar, weather_classes, [WEATHER_SOURCE, LIGHT_SOURCE], release8=False)
        results["weather-multi"] = (_run(jar, weather_classes, "WeatherNativeOracle", ["multi"], timeout),
                                   _run(jar, weather_classes, "WeatherNativeOracle", ["multi"], timeout))
        default_run = _run(jar, weather_classes, "WeatherNativeOracle", [], timeout)
        if default_run.returncode != 0:
            raise DimensionsError("weather default mode failed: " + default_run.stderr.decode("utf-8", "replace")[:1000])
        existing = (ROOT / "tests/fixtures/weather_tick/native.tsv").read_bytes()
        if default_run.stdout != existing:
            raise DimensionsError("weather default mode output differs from the existing frozen fixture")
        return results


def _require_clean(result, label):
    if result.returncode != 0:
        raise DimensionsError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:3000])
    if b"Traceback" in result.stderr:
        raise DimensionsError(label + " printed a traceback")


def write_fixtures(root=ROOT, jar=None, timeout=180):
    jar = pinned_jar(jar or JAR)
    captures = live_capture(jar, timeout)
    for oracle in ("portal", "transport"):
        for result in captures[oracle]:
            _require_clean(result, oracle)
    sources = _source_bytes()
    manifest, outputs = build_manifest(jar, sources, captures)
    path = root / FIXTURE
    path.mkdir(parents=True, exist_ok=True)
    (path / "input.tsv").write_bytes(input_bytes())
    (path / "portal-native.tsv").write_bytes(outputs["portal"])
    (path / "transport-native.tsv").write_bytes(outputs["transport"])
    (path / "weather-multi-native.tsv").write_bytes(outputs["weather-multi"])
    (path / "audit.json").write_bytes(manifest_bytes(manifest))
    (path / "provenance.json").write_bytes(provenance_bytes(manifest))
    return check_fixtures(root)


def compare_live(root=ROOT, jar=None, timeout=180):
    cases, outputs, manifest, _ = check_fixtures(root)
    jar = pinned_jar(jar or JAR)
    captures = live_capture(jar, timeout)
    for oracle in ("portal", "transport"):
        for result in captures[oracle]:
            _require_clean(result, oracle)
        first, second = captures[oracle]
        if first.stdout != outputs[oracle] or second.stdout != outputs[oracle]:
            raise DimensionsError(oracle + " live native capture differs from fixture")
        if normalize_audit(first.stderr) != normalize_audit(second.stderr):
            raise DimensionsError(oracle + " live native audits differ")
        if normalize_audit(first.stderr).decode("ascii").rstrip("\n") != manifest["native_audit"][oracle]:
            raise DimensionsError(oracle + " live native audit differs from audit.json")
    first, second = captures["weather-multi"]
    _require_clean(first, "weather-multi")
    if first.stdout != outputs["weather-multi"] or second.stdout != outputs["weather-multi"]:
        raise DimensionsError("weather-multi live native capture differs from fixture")
    return cases, outputs


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="capture fixtures once with two fresh JVMs per oracle")
    parser.add_argument("--live", action="store_true", help="compare a fresh native capture with committed fixtures")
    parser.add_argument("--jar", type=Path, help="explicit client JAR path (hash is always enforced)")
    parser.add_argument("--timeout", type=float, default=180)
    args = parser.parse_args(argv)
    try:
        if args.write:
            cases, outputs, _, _ = write_fixtures(jar=args.jar, timeout=args.timeout)
            print("PASS: wrote/verified DIMENSIONS-001 fixtures; cases=%d; portal_sha256=%s transport_sha256=%s weather_multi_sha256=%s"
                  % (len(cases), sha256(outputs["portal"]), sha256(outputs["transport"]), sha256(outputs["weather-multi"])))
            if not args.live:
                return 0
        cases, outputs, _, _ = check_fixtures()
        if args.live:
            compare_live(jar=args.jar, timeout=args.timeout)
        print("PASS: DIMENSIONS-001 fixtures; cases=%d; portal_sha256=%s transport_sha256=%s weather_multi_sha256=%s"
              % (len(cases), sha256(outputs["portal"]), sha256(outputs["transport"]), sha256(outputs["weather-multi"])))
        return 0
    except (DimensionsError, OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile,
            json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
