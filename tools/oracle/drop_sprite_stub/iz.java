/** Minimal item-stack input; native bb consumes these public fields and methods. */
public final class iz {
  public int a;
  public int b;
  public int c;
  private final int damage;
  private final int icon;
  public iz(int id, int count, int icon) {
    this.c = id;
    this.a = count;
    this.icon = icon;
    this.damage = 0;
  }
  public int b() { return icon; }
  public int i() { return damage; }
}
