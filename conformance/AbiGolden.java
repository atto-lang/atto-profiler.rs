import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;
import java.util.HexFormat;

/** Independent JVM ABI vector; not an Atto compiler or guest test. */
public final class AbiGolden {
    private static final int SIZE = 64;
    private static final byte[] EXPECTED = HexFormat.of().parseHex(
        "0101000000000000" + "0100000000000000" + "0000000000000000" +
        "0000000000000000" + "0200000000000000" + "0300000000000000" +
        "0100000000000000" + "0800000000000000");

    private static void check(boolean condition) {
        if (!condition) throw new AssertionError("ABI mismatch");
    }

    public static void main(String[] args) {
        long[] fields = {1, 0, 0, 2, 3, 1, 8};
        ByteBuffer b = ByteBuffer.allocate(SIZE).order(ByteOrder.LITTLE_ENDIAN);
        b.put(0, (byte) 1);
        b.put(1, (byte) 1);
        for (int i = 0; i < fields.length; i++) b.putLong(8 + i * 8, fields[i]);
        check(Arrays.equals(b.array(), EXPECTED));
        ByteBuffer read = ByteBuffer.wrap(EXPECTED).order(ByteOrder.LITTLE_ENDIAN);
        for (int i = 0; i < fields.length; i++) check(read.getLong(8 + i * 8) == fields[i]);
        long[] bounds = {0L, 1L, -1L, 0x0102030405060708L, Long.MIN_VALUE};
        String[] expectedHex = {"0000000000000000", "0100000000000000",
            "ffffffffffffffff", "0807060504030201", "0000000000000080"};
        for (int i = 0; i < bounds.length; i++) {
            ByteBuffer word = ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN);
            word.putLong(0, bounds[i]);
            check(HexFormat.of().formatHex(word.array()).equals(expectedHex[i]));
            check(word.getLong(0) == bounds[i]);
        }
        check(ByteBuffer.wrap(EXPECTED).order(ByteOrder.BIG_ENDIAN).getLong(8) != 1L);
        System.out.println("JVM golden record, 5 unsigned bit-pattern boundaries, wrong-endian control passed");
    }
}
