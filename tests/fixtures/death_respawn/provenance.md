# SURVIVAL-001-C02 native death/respawn corpus provenance

Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.
No damage, armor, death, drop, timer or respawn formula is reimplemented in
this adapter; every row is native output.
jar_sha256=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
jar_size=1465375
oracle_source_sha256=f4fddd94d9c06baf094c405453e969ab16c2a88756145c862fd44edb3b1f39aa
java_runtime=17.0.21.1
java_vendor=Arch Linux
platform=Linux/amd64
classes=br:7630e1b689991315959aa54dfe3c91c3c5d01656d155fef35f3deb5e4d3a9296,ch:3a9f2d7c851ab129cc536494acc34cbee12952d472096ca2d89c49af7b6eebc7,cl:084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343,dc:87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493,du:4f7a86fbc21cd08f52336e311ebc71652c383ebae0730798bccaf1322286ffd3,dw:6fed57e852ed35892c165d37bb0dfe6b8585a3c2aa70b791d9316868e93f0f47,eq:81a4cf4a682b2c830e78160d944aa71342e2f6b6d415863c9f18600b08cd191f,fd:b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100,gm:f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7,gs:52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202,hl:403c67f6e31523ad11931b707effdaedf34a49154b9e1138b7d55ef5b3b1f665,ix:03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009,iz:3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6,jl:6d2e9bd2062c7a8641e83ddd2ef1fe72a8a0efc5170c9856eaa4392436f65569,ke:579a6c6f21a32752f3debc8d17f66abba9a7581f288f0e06603930ff7efef8d9,ls:b70fbb1499cd1b37ef27dd5dec7637c7338439ef03fe13012dca93fb2326d078,net.minecraft.client.Minecraft:db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3,ob:c367f0a0b4467234a3d30690106b2adde8ad74f7c80db285fefe1f75101c3147,qq:10c63e03905247af1fdc0fd6522e0069948a7735e87a2f8a5d0db65d3cbf03f1,sn:b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be,ud:c8f7c75b4ed4938efaa958e809c0a615cf8902ded88a87e1d3b98e3221d337a8,uu:caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845,xa:8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa
method_descriptors=ls.a(sn,int):boolean;ls.b(int):void;ls.b(sn):void;ls.U():void;gs.a(sn,int):boolean;gs.b(int):void;gs.b(sn):void;gs.K():void;gs.p_():void;gs.a(fd,br):br;sn.K():void;ix.g():void;ix.e(int):void;ix.f():int;dw.a(gs):void;hl.<init>(fd,double,double,double,iz):void;ch.<init>():void;ch.a(ke):void;ke.<init>(int,int,int,java.lang.String):void;net.minecraft.client.Minecraft.a(boolean,int):void;net.minecraft.client.Minecraft.a(da):void;dc.p_():void;ud.<init>():void

Commands (from the repository root):
  javac --release 8 -Xlint:-options -encoding UTF-8 -cp <client-jar> -d <classes> tools/oracle/src/DeathRespawnOracle.java
  javac --release 8 -Xlint:-options -encoding UTF-8 -d <classes> tools/oracle/game_over_stub/org/lwjgl/LWJGLException.java
  java -XX:-UsePerfData -Xmx512m -cp <classes>:<client-jar> DeathRespawnOracle <client-jar> < tests/fixtures/death_respawn/input.tsv

Synthetic environment: SpyWorld extends fd via Unsafe (the fd constructor never
runs); SpyPlayer extends dc via Unsafe; SpyMinecraft extends Minecraft via Unsafe;
SpyController extends ob; SpyContainer extends dw; SpyLoadingScreen extends mk;
SpyStats extends xi; SpyChunkProvider implements cl; SpyWorldProvider extends xa.
Overrides record calls and isolate side effects only: no window, no GUI render, no
save/level access, no network, no chunk store. Minecraft.a(boolean,int) and
Minecraft.a(da) are the real methods; the real private loading loop runs and is
counted. org.lwjgl.LWJGLException is the accepted linkage-only stub from the
game_over oracle; it has no behavior.

Fixture hashes:
  input.tsv=b3fdfe3ce02cd00bb4d3556712b08c626509d5e87e0686ad03aaed4caf54fd50
  native.tsv=8d2b774e9173f30a337eb70bfd9f7bb065e0da93d9ab9174f58f3a6c4384c996
  audit.json=974dcaf557931ce182ad8d0433465467587f6ddd00d3b6bf8c69e176a84335fb

Not verified: Rust A03/A04, rendering or pixel parity, a real window or GPU,
multiplayer/server behavior, world storage, Nether provider dimension transfer
(kx branch), enchantment/protection armor path, mob death loot, and any world
or save file (none is loaded or written).
