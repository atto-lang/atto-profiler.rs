/* Independent native/Wasm reference, NOT an Atto compiler producer. */
#include <stdint.h>
#include <stddef.h>
#ifdef NATIVE
#include <stdio.h>
#endif
static uint8_t frame[64];
static uint32_t counts[2][3]; /* entered, normal, exceptional */
static uint8_t saturated[2];
static uint32_t next_stage;
static void bump(unsigned site, unsigned field) {
    if (counts[site][field] == UINT32_MAX) saturated[site] = 1;
    else ++counts[site][field];
}
static int divide(int64_t n, int64_t d, int64_t *result) {
    bump(0, 0);
    if (d == 0 || (n == INT64_MIN && d == -1)) { bump(0, 2); return 0; }
    *result = n / d;
    bump(0, 1); return 1;
}
static int outer(int64_t n, int64_t d, int64_t *result) {
    bump(1, 0);
    if (!divide(n, d, result) || *result == INT64_MAX) { bump(1, 2); return 0; }
    ++*result;
    bump(1, 1); return 1;
}
static void put(unsigned offset, uint64_t value, unsigned width) {
    for (unsigned i = 0; i < width; ++i) frame[offset+i] = (uint8_t)(value >> (8*i));
}
/* The host copies each frame before invoking the next stage. */
uintptr_t emit_counts(uint32_t stage) {
    if (stage != next_stage || stage > 2) return 0;
    int64_t result = 0;
    if (stage == 1) {
        if (!outer(40,1,&result) || result != 41) return 0;
        if (!outer(42,2,&result) || result != 22) return 0;
        if (!outer(-7,2,&result) || result != -2) return 0;
        if (outer(7,0,&result) || outer(INT64_MIN,-1,&result) || outer(INT64_MAX,1,&result)) return 0;
    } else if (stage == 2) {
        if (!outer(8,2,&result) || result != 5 || outer(1,0,&result)) return 0;
    }
    for (unsigned i = 0; i < sizeof frame; ++i) frame[i] = 0;
    const uint8_t magic[8] = {65,84,84,79,67,67,48,49};
    for (unsigned i = 0; i < 8; ++i) frame[i] = magic[i];
    put(8,2,4); put(16,stage,8);
    for (unsigned i = 0; i < 2; ++i) {
        unsigned offset = 24 + i*20;
        put(offset,i+1,4);
        for (unsigned j = 0; j < 3; ++j) put(offset+4+j*4,counts[i][j],4);
        frame[offset+16] = saturated[i];
    }
    ++next_stage;
    return (uintptr_t)frame;
}
#ifdef NATIVE
int main(void) {
    if (emit_counts(1) != 0) return 1;
    for (uint32_t stage = 0; stage < 3; ++stage) {
        uintptr_t p = emit_counts(stage);
        if (!p || fwrite((const void *)p,1,64,stdout) != 64 || emit_counts(stage) != 0) return 1;
    }
    return emit_counts(3) != 0 || fflush(stdout) != 0;
}
#endif
