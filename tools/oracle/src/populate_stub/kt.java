import java.util.Random;

public class kt extends pg {
  private final Object real;

  public kt(int a) {
    real = PopulateOracle.newReal("kt", new Class<?>[]{int.class}, Integer.valueOf(a));
    PopulateOracle.featureConstruct("kt", Integer.valueOf(a));
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("kt", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
