# SURVIVAL-001-C01 native durability corpus provenance

Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.
No durability formula is reimplemented in this adapter; all rows are native output.
jar_sha256=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
jar_size=1465375
oracle_source_sha256=e89234967256a3f5c50c5a04dff7ce7d1ba77daeb162c4117992be58662ea032
java_runtime=17.0.21.1
java_vendor=Arch Linux
platform=Linux/amd64
classes=gm:f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7,gs:52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202,iz:3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6
method_descriptors=iz.<init>(int,int,int):void;iz.a(int,sn):void;iz.h():int;iz.i():int;iz.j():int;iz.e():boolean;iz.g():boolean;iz.c():int;iz.b(int):void;gm.c:gm[];gm.f():int;gs.a(vr,int):void;jl.F:vr[]
max_damage=256:250,267:250,276:1561,359:238

Commands (from the repository root):
  javac --release 8 -Xlint:-options -encoding UTF-8 -cp <client-jar> -d <classes> tools/oracle/src/DurabilityOracle.java
  java -XX:-UsePerfData -Xmx512m -cp <classes>:<client-jar> DurabilityOracle <client-jar> < tests/fixtures/durability/input.tsv

Holder: Unsafe-allocated HolderPlayer extends gs; the gs constructor is never
executed. Its a(vr, int) override only records the native stat notification and
verifies that the stat index equals the damaged stack item ID.
repeat_until_break starts from the count in input.tsv, damage 0, amount 1 and a
player holder; every step is a row until count reaches 0 (bounded by count*(max+2)).

Fixture hashes:
  input.tsv=bd64fdc7a0587e6e68726bfff42d7f5132fdabdcecda9f633c64ab4072ce25df
  native.tsv=e4cd8492b467b757ff7b4e5217532f4f0fbf26415e9e44e93a756c26fd0f78cc
  audit.json=bdfbc3132e40b22bdebd8c8815978df19e3b4b3748e6edd8b344db4c1fc41447

Not verified: inventory removal of a broken stack, attack/block/armor wear call
sites, NBT persistence, any Rust implementation, multiplayer/server behavior.
