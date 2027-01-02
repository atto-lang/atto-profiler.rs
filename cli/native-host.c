/* Linked into one nominal atto-source.cranelift object by `atto-profiler run-native`.
 * When the guest returns, writes $ATTO_PROFILER_OUT: status and result (i64),
 * then one CALL_COUNTS_V1 frame. A guest that dies has calls that never ended,
 * so it leaves no file.
 *
 * With ATTO_PROFILER_HOSTED it goes into a program of atto-source.llvm's native
 * runtime, which has its own main. It then writes the frame when the process
 * exits, with zeros for status and result. A process that is killed writes none. */
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* entered, normal, exceptional; 2^32 means "more than UINT32_MAX". */
extern int64_t atto_prof_calls_v1[ATTO_PROFILER_FUNCTIONS][3];
static unsigned char out[16 + 24 + ATTO_PROFILER_FUNCTIONS * 20];

static void put(size_t at, uint64_t value, size_t width) {
    for (size_t i = 0; i < width; ++i) out[at + i] = (unsigned char)(value >> (8 * i));
}

static int create(void) {
    const char *path = getenv("ATTO_PROFILER_OUT");
    int file = path ? open(path, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0600) : -1;
    if (file < 0) fputs("atto-profiler: cannot create the result file\n", stderr);
    return file;
}

static int report(int file, int32_t status, int64_t result) {
    put(0, (uint64_t)(int64_t)status, 8);
    put(8, (uint64_t)result, 8);
    memcpy(out + 16, "ATTOCC01", 8);
    put(24, ATTO_PROFILER_FUNCTIONS, 4);
    put(32, 1, 8);
    for (size_t i = 0; i < ATTO_PROFILER_FUNCTIONS; ++i) {
        size_t row = 40 + i * 20;
        put(row, i + 1, 4);
        /* Threads may still run: a call is entered before it ends, so the ends are read first. */
        for (size_t j = 3; j-- > 0;) {
            uint64_t count = (uint64_t)__atomic_load_n(&atto_prof_calls_v1[i][j], __ATOMIC_SEQ_CST);
            if (count > UINT32_MAX) {
                count = UINT32_MAX;
                out[row + 16] = 1;
            }
            put(row + 4 + j * 4, count, 4);
        }
    }
    for (size_t at = 0; at < sizeof out;) {
        ssize_t n = write(file, out + at, sizeof out - at);
        if (n <= 0) return 125;
        at += (size_t)n;
    }
    return close(file) ? 125 : 0;
}

#ifdef ATTO_PROFILER_HOSTED
__attribute__((destructor)) static void at_exit(void) {
    int file = create();
    if (file >= 0) report(file, 0, 0);
}
#else
extern int32_t oreslang_nominal_entry_v1(int64_t *);

int main(void) {
    int64_t result = 0;
    int file = create();
    if (file < 0) return 125;
    int32_t status = oreslang_nominal_entry_v1(&result);
    return report(file, status, result);
}
#endif
