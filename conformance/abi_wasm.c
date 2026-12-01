/* Freestanding Wasm reference producer, not an Atto compiler producer. */
#include <stdint.h>
static uint8_t record[64];
static void put64(unsigned offset, uint64_t value) {
    for (unsigned i = 0; i < 8; ++i) record[offset + i] = (uint8_t)(value >> (8 * i));
}
uint32_t emit_record(uint32_t kind) {
    if (kind < 1 || kind > 4) return 0;
    for (unsigned i = 0; i < 64; ++i) record[i] = 0;
    record[0] = 1;
    record[1] = (uint8_t)kind;
    put64(8, 1);
    put64(16, kind - 1);
    put64(24, UINT64_C(0x0102030405060708));
    put64(32, 2);
    if (kind <= 2) {
        put64(40, 3);
        put64(48, 1);
    }
    put64(56, kind == 1 ? 8 : kind == 2 ? 0 : kind == 3 ? UINT64_MAX : 17);
    return (uint32_t)(uintptr_t)record;
}
