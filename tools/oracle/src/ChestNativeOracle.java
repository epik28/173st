import java.io.*;
import java.nio.file.*;
public final class ChestNativeOracle {
  static void check(boolean b,String s){if(!b)throw new AssertionError(s);}
  public static void main(String[] args)throws Exception{
    if(args[0].equals("write")){
      js chest=new js();chest.e=12;chest.f=64;chest.g=-3;chest.a(0,new iz(1,5,0));chest.a(26,new iz(17,2,3));nu tag=new nu();chest.b(tag);tag.a("Future",123);
      sp items=tag.l("Items");((nu)items.a(0)).a("Extra",456);
      try(DataOutputStream out=new DataOutputStream(Files.newOutputStream(Path.of(args[1])))){ij.a(tag,out);}
      check(chest.a()==27,"size");System.out.println("native write PASS");
    } else {
      nu tag;try(DataInputStream in=new DataInputStream(Files.newInputStream(Path.of(args[1])))){tag=(nu)ij.b(in);check(in.read()==-1,"trailing");}
      check(tag.e("Future")==123,"tile extension");sp entries=tag.l("Items");boolean found=false;for(int i=0;i<entries.c();i++){nu item=(nu)entries.a(i);if(item.c("Slot")==0){check(item.e("Extra")==456,"item extension");found=true;}}check(found,"item 0 missing");
      js chest=new js();chest.a(tag);check(chest.a()==27,"slots");check(chest.e==12&&chest.f==64&&chest.g==-3,"position");
      check(chest.f_(0).c==1&&chest.f_(0).a==7,"slot 0");check(chest.f_(13).c==35&&chest.f_(13).a==3&&chest.f_(13).i()==14,"slot 13");check(chest.f_(26).c==17&&chest.f_(26).a==2&&chest.f_(26).i()==3,"slot 26");
      nu roundtrip=new nu();chest.b(roundtrip);check(roundtrip.l("Items").c()==3,"resave count");System.out.println("native read/resave PASS");
    }
  }
}
