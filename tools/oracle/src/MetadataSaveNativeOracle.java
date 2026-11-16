import java.io.*;
import java.nio.file.*;
public class MetadataSaveNativeOracle {
 public static void main(String[] args)throws Exception{
  try(DataInputStream in=new DataInputStream(Files.newInputStream(Path.of(args[0])))){
   nu level=((nu)ij.b(in)).k("Level"); byte[] ids=level.j("Blocks"), data=level.j("Data"), block=level.j("BlockLight"),sky=level.j("SkyLight");
   int i=(3<<11)|(4<<7)|10; if(ids[i]!=17||ids[i+1]!=35||(data[i>>1]&255)!=0xe2)throw new AssertionError("incorrect IDs or nibbles");
   for(byte x:block)if(x!=0)throw new AssertionError("block light changed");for(byte x:sky)if(x!=0)throw new AssertionError("sky light changed");
   if(level.f("Custom")!=42)throw new AssertionError("unknown tag lost");
   System.out.println("PASS native qj+NBT: independent log/wool metadata nibbles, preserved light and unknown tag");
  }
 }
}
