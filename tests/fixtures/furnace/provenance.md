# SURVIVAL-001-C01 native furnace corpus provenance

Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.
No furnace formula is reimplemented in this adapter; all rows are native output.
jar_sha256=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
jar_size=1465375
oracle_source_sha256=3b5cb01c001a1444a52a09e513b2f17964da9a59026c1fd878e78723979e667e
java_runtime=17.0.21.1
java_vendor=Arch Linux
platform=Linux/amd64
classes=ey:e9d2808172d084d16674eb95b8f86ca15fdf2d169c03801c991242295dc1591b,fd:b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100,gm:f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7,iz:3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6,ow:b3d2c691cab2c8f78ba810a214e235b80f42c549a32453ada6b3b563c0b189cf,sk:c445dab114efdae829316fe31735122e28bbdffef579a6e28700b29fc10ab61d,tc:95d1a4324f5a69967a20841d5a3fbdfd33985463aa1c763699e4c894b4d1b277,uu:caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845
method_descriptors=sk.<init>():void;sk.n_():void;sk.l():boolean;sk.k():void;sk.a(iz):int;sk.a(int,iz):void;sk.f_(int):iz;sk.d():int;sk.b():boolean;ey.a():ey;ey.b():java.util.Map;ey.a(int):iz;iz.<init>(int,int,int):void;iz.h():int;iz.e():boolean;iz.j():int;iz.g():boolean;iz.c():int;gm.f():int;gm.c:gm[];fd.B:boolean;tc.a(boolean,fd,int,int,int):void

Commands (from the repository root):
  javac --release 8 -Xlint:-options -encoding UTF-8 -cp <client-jar> -d <classes> tools/oracle/src/FurnaceOracle.java
  java -XX:-UsePerfData -Xmx512m -cp <classes>:<client-jar> FurnaceOracle <client-jar> ticks < tests/fixtures/furnace/input.tsv
  java -XX:-UsePerfData -Xmx512m -cp <classes>:<client-jar> FurnaceOracle <client-jar> registry

Tick world: Unsafe-allocated TrackedWorld extends fd; the fd constructor is never
executed and no save handler is touched. It records only set_block, set_meta,
set_te and mark_dirty writes; get_block_metadata returns 2.
Slots are installed with the native sk.a(int, iz); every tick calls native sk.n_().
canSmelt is the private native sk.l() called by reflection before and after each tick.
k_calls is counted by a real sk subclass whose k() override calls super.k().
Private native l()/a(iz) calls made inside n_() cannot be intercepted without
bytecode instrumentation; l_direct_calls and fuel_ticks_calls count only calls the
adapter makes itself, while slot/cook/burn transitions prove the internal execution.

Fixture hashes:
  input.tsv=3f55cc589ffff2d96677f8e899a3970a50b2c983e2f21ee9a8ee04b8828960e6
  native.tsv=a86487c461154a74d881b6741da50d386460072a9c3fcc99f94a7bbfa2818820
  registry.tsv=31065cdd9c80757c1b5523510f387be2a1be595dfe016ac770ba5af76bb3a116
  audit.json=c3c4f72e9a0fff619a35671a92cde16bcfe0c8f56578878b0af360056b3573b2

Not verified: furnace GUI/container layout, NBT persistence, any Rust implementation,
multiplayer/server behavior, and worlds or saves (no world is loaded or written).
