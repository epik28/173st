# ENTITIES-002 native mob model geometry corpus provenance

Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.
Models are constructed normally and rendered with ko.a(0,0,0,0,0,0.0625f);
ko.m=0.0f, ko.n=false (pose P0). No entity, world or OpenGL context is created.
jar_sha256=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
source_sha256=7255c074510018bf9bffba9d30a2921fbad4ef5487437a2700cee4e1826c74e8
gl_stub_sha256=4da5b0b1bafe4b46dd448ceaa3c1f4017ce211af36e430f97f6df7c0cbdbff56
java_compile_release=8
gl_context=false; world_instances=0; GL11 is a no-op stub that counts glDrawArrays
native_calls=ko.a(FFFFFF);ko.b(FFFFFF);ps.a(F);tz.a(nw,F);nw.b();nw.b(FFF);nw.a(DDDDD);nw.a();ge.a(I);GL11.glDrawArrays
method_signatures=ko.a(FFFFFF)V;ko.b(FFFFFF)V;ps.a(F)V;ps.a(FFF)V;ps.a(FFFIIIF)V;tz.a(Lnw;F)V;tz.<init>([Lib;IIII)V;ib.<init>(FFFFF)V;nw.a()V;nw.b()V;nw.b(FFF)V;nw.a(DDDDD)V;ge.a(I)I;in.a(F)F;in.b(F)F;il.<init>()V;eh.<init>()V;mw.<init>()V;ej.<init>()V
parts are ordered lexicographically by <declaring_class>.<field>;
part_index is the 0-based index in the global 28-part order (cases Creeper,Pig,Sheep,Zombie);
quads are 0..5 and corners 0..3; floats are raw Float.floatToRawIntBits as 8 lowercase hex.
Vertex x/y/z come from Vec3 doubles that are exactly float-representable and are
therefore written as their exact float bits; the oracle fails on any lossy double.
tz.b must be 4 and tz.c must be false for every quad; the oracle fails otherwise.
case_count=4
part_count=28
vertex_count=672
row_count=704
part_counts=Creeper:7,Pig:6,Sheep:6,Zombie:9
rendered_counts=Creeper:6,Pig:6,Sheep:6,Zombie:7
native.tsv sha256=2aa5bfc45b52c1cd0ceb3931499fa526df107afef385558ca202215437ae8c9e

## Exact javap signatures

```
ko: public abstract class ko
    public void a(float,float,float,float,float,float)
    public void b(float,float,float,float,float,float)
    public void a(ls,float,float,float)
    public float m; public boolean n
ps: public ps(int,int)
    public void a(float,float,float,int,int,int)
    public void a(float,float,float,int,int,int,float)
    public void a(float,float,float)
    public void a(float)
    public float a; public float b; public float c
    public float d; public float e; public float f
    public boolean g; public boolean h; public boolean i
tz: public tz(ib[],int,int,int,int)
    public void a(nw,float)
    public ib[] a; public int b; private boolean c
ib: public ib(float,float,float,float,float)
    public ib a(float,float)
    public bt a; public float b; public float c
nw: public void a(); public void b()
    public void b(float,float,float)
    public void a(double,double,double,double,double)
ge: public static synchronized int a(int)
il: public il(); public il(float)
eh: public eh(); public eh(float)
mw: public mw()
ej: public ej()
gv: public gv(ko,float)
m:  public m()
me: public me(ko,ko,float)
xy: public xy(ko,ko,float)
yx: public yx()
v:  public v(fh,float)
th: public bw a(java.lang.Class); public bw a(sn)
    public void a(sn,double,double,double,float,float)
bw: public abstract void a(sn,double,double,double,float,float)
```

Only ko ps tz ib bt nw ge il eh nn mw ej fh in are loaded and hash-pinned by
C01; the renderer signatures gv/m/me/xy/yx/v/th/bw are recorded for context.
No Rust code, JAR, class file, save or game asset is stored in Git.
