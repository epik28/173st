# ENTITIES-001 native mob/entity corpus provenance

Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.
jar_sha256=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
source_sha256=614b832c3844dcbf1cd64f2daca3468f330cde64ec8c4beeb4e28c606c74fda6
java_compile_release=8
instances=sun.misc.Unsafe.allocateInstance of subclasses; RNG via reflection (sn.bs, fd.r)
world=synthetic fd subclass returning deterministic block/material/collision answers
native_calls=jc.a(String,fd);ls.a(sn,int);ls.b(sn);ls.q();ii.E();gz.o();fw.a(...);cy.n_()
registry=jc static maps jc.a(String,fd) + jc.a(sn)/jc.b(sn) cross-check for four in-scope mobs
method_signatures=jc.a(String,fd):sn;jc.a(sn):int;jc.b(sn):String;ls.a(sn,int):boolean;ls.b(sn):void;ls.q():void;ls.b(int):void;ii.E():void;gz.g_():sn;gz.o():void;gz.a(sn,float):void;fw.a(sn,sn,float):dh;fw.a(sn,int,int,int,float):dh;cy.n_():void;cy.d():void;fd.a(sn,int,int,int,float):dh
synthetic_mutations=separate from live rows; no GUI/LWJGL, no user world, no server JAR
case_count=64
row_count=472
row_type_counts=ai:64,damage:64,drops:64,path:64,registry:24,spawn:64,target:64,wander:64
math_random_calls=0 (source supplied, distance > 0.01)
native.tsv sha256=7ef554a840e1a014b9ad82ac94f9c8fdb6c350a075a94f7de427554616afa47a
Columns are tab separated with LF endings; doubles are Double.doubleToRawLongBits as 16 hex.
No Rust code, JAR, class file, save or game asset is stored in Git.
