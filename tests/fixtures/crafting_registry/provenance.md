# CRAFTS-001 native crafting registry provenance

Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.
jar_sha256=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
source_sha256=aed616a811422747322408b1cd6786dccc84ee982b8b0bc2fabd119a32eee76f
java_compile_release=8
bootstrap=Class.forName(uu) before hk.a(); hk.<clinit> stdout suppressed
registry=hk.a().b(); cross-checked against field hk.b; native ky order verified with ky.a(dt,dt)
native_fields=is.b width; is.c height; is.d iz[] row-major; is.e result;
  tt.a result; tt.b List ingredients; iz.c id; iz.a count; iz.i() damage (-1 wildcard)
recipe_count=151
class_counts=is:120,tt:31
ingredient_count=642
wildcard_count=204
distinct_item_ids=143
native.tsv sha256=fd43f11455c9d138fc7dadc9595485bd1fc0341ae4aae4aef87888ccf4c47c49
limits.tsv sha256=8af15e37057f13cb965798e2d10d5056ed6cb2c9137d16a4b3516977c09c3b63
limits=iz.c() count limit and iz.j() damage limit for every distinct recipe item ID
Columns: index, kind, width, height, ingredients (comma CSV id:count:damage or -),
  result_id, result_count, result_damage; fields are tab separated with LF endings.
No Rust code, decompilation, JAR, class file, save or game asset is stored in Git.
