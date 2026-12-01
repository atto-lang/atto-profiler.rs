/* Linux reference: actual self executable mapping, not a perf collector. */
#define _GNU_SOURCE
#include <assert.h>
#include <inttypes.h>
#include <link.h>
#include <stdint.h>
#include <stdio.h>

static int marker(void) { return 42; }
struct observation { uintptr_t ip; uint64_t file; unsigned matches; };
static int visit(struct dl_phdr_info *info, size_t size, void *arg) {
    (void)size;
    struct observation *o = arg;
    for (unsigned i = 0; i < info->dlpi_phnum; ++i) {
        const ElfW(Phdr) *p = &info->dlpi_phdr[i];
        if (p->p_type != PT_LOAD || !(p->p_flags & PF_X)) continue;
        uintptr_t begin = info->dlpi_addr + p->p_vaddr;
        if (o->ip < begin || o->ip - begin >= p->p_filesz) continue;
        assert(o->file >= p->p_offset && o->file - p->p_offset < p->p_filesz);
        uint64_t linked = p->p_vaddr + (o->file - p->p_offset);
        assert(linked == o->ip - info->dlpi_addr);
        ++o->matches;
    }
    return 0;
}
int main(void) {
    assert(marker() == 42);
    struct observation o = { .ip = (uintptr_t)&marker };
    FILE *maps = fopen("/proc/self/maps", "r");
    assert(maps);
    char line[4096];
    unsigned mappings = 0;
    while (fgets(line, sizeof(line), maps)) {
        uintptr_t start, end;
        uint64_t offset;
        char perms[5];
        if (sscanf(line, "%" SCNxPTR "-%" SCNxPTR " %4s %" SCNx64,
                   &start, &end, perms, &offset) != 4) continue;
        if (o.ip < start || o.ip >= end || perms[2] != 'x') continue;
        assert(UINT64_MAX - offset >= o.ip - start);
        o.file = offset + (o.ip - start);
        ++mappings;
    }
    assert(fclose(maps) == 0 && mappings == 1);
    dl_iterate_phdr(visit, &o);
    assert(o.matches == 1);
    puts("self executable mapping and linked address agree");
}
