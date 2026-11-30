import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;

/** Independent JVM reader of actual Wasm-produced bytes, not an Atto backend. */
public final class AbiTransfer {
    private static final int SIZE = 64;
    private static void check(boolean condition) {
        if (!condition) throw new AssertionError("ABI transfer mismatch");
    }
    private static boolean valid(byte[] bytes) {
        if (bytes.length != SIZE || bytes[0] != 1) return false;
        int kind = Byte.toUnsignedInt(bytes[1]);
        if (kind < 1 || kind > 4) return false;
        for (int i = 2; i < 8; i++) if (bytes[i] != 0) return false;
        ByteBuffer b = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN);
        long stream = b.getLong(8), site = b.getLong(32);
        long identity = b.getLong(40), generation = b.getLong(48), value = b.getLong(56);
        if (stream == 0 || site == 0) return false;
        if (kind <= 2) return identity != 0 && generation != 0 && (kind != 2 || value == 0);
        return identity == 0 && generation == 0 && (kind != 3 || value != 0);
    }
    private static byte[] changed(byte[] original, int offset, long value) {
        byte[] copy = original.clone();
        ByteBuffer.wrap(copy).order(ByteOrder.LITTLE_ENDIAN).putLong(offset, value);
        return copy;
    }
    public static void main(String[] args) throws Exception {
        Path path = Path.of(args[0]);
        check(Files.size(path) == 4L * SIZE);
        byte[] data = Files.readAllBytes(path);
        check(data.length == 4 * SIZE);
        int negatives = 0;
        for (int k = 1; k <= 4; k++) {
            byte[] r = Arrays.copyOfRange(data, (k - 1) * SIZE, k * SIZE);
            check(valid(r));
            ByteBuffer b = ByteBuffer.wrap(r).order(ByteOrder.LITTLE_ENDIAN);
            check(r[1] == k && b.getLong(8) == 1 && b.getLong(16) == k - 1);
            check(b.getLong(24) == 0x0102030405060708L && b.getLong(32) == 2);
            check(b.getLong(40) == (k <= 2 ? 3 : 0) && b.getLong(48) == (k <= 2 ? 1 : 0));
            check(b.getLong(56) == new long[]{8, 0, -1L, 17}[k - 1]);
            for (int i = 2; i < 8; i++) {
                byte[] bad = r.clone(); bad[i] = 1; check(!valid(bad)); negatives++;
            }
            byte[] bad = r.clone(); bad[0] = 2; check(!valid(bad)); negatives++;
            bad = r.clone(); bad[1] = 5; check(!valid(bad)); negatives++;
            check(!valid(Arrays.copyOf(r, 63))); negatives++;
            check(!valid(Arrays.copyOf(r, 65))); negatives++;
            check(!valid(changed(r, 8, 0))); negatives++;
            check(!valid(changed(r, 32, 0))); negatives++;
            check(!valid(changed(r, 40, k <= 2 ? 0 : 1))); negatives++;
            check(!valid(changed(r, 48, k <= 2 ? 0 : 1))); negatives++;
            if (k == 2 || k == 3) {
                check(!valid(changed(r, 56, k == 2 ? 1 : 0))); negatives++;
            }
        }
        check(negatives == 58);
        System.out.println("4 transferred records and " + negatives + " malformed-record checks passed");
    }
}
