/* Independent fixed-storage host reference; not compiler-generated Atto. */
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define CHECK(x) do { if (!(x)) { fprintf(stderr,"failure at line %d\n",__LINE__); exit(1); } } while (0)
enum result { DISABLED, FULL, INVALID, RECORDED };
struct capture { uint8_t (*slots)[64]; size_t cap, len; uint64_t lost; int enabled; };
static void put64(uint8_t *p, uint64_t v) { for (unsigned i=0;i<8;i++) p[i]=(uint8_t)(v>>(8*i)); }
static uint64_t get64(const uint8_t *p) { uint64_t v=0; for(unsigned i=0;i<8;i++) v|=(uint64_t)p[i]<<(8*i); return v; }
static enum result record(struct capture *c, unsigned action, unsigned *calls) {
    if (!c->enabled) return DISABLED;
    if (c->len==c->cap) { if(c->lost!=UINT64_MAX)c->lost++; return FULL; }
    ++*calls;
    if (action==2) { if(c->lost!=UINT64_MAX)c->lost++; return INVALID; }
    uint8_t *p=c->slots[c->len]; memset(p,0,64); p[0]=1; p[1]=4;
    put64(p+8,7); put64(p+16,c->len); put64(p+24,action); put64(p+32,23); put64(p+56,action);
    c->len++; return RECORDED;
}
int main(void) {
    unsigned cases=0,steps=0;
    for (unsigned enabled=0;enabled<2;enabled++) for(size_t cap=0;cap<=4;cap++) for(unsigned code=0;code<729;code++) {
        uint8_t slots[5][64]; memset(slots,0xA5,sizeof slots);
        struct capture c={slots,cap,0,0,(int)enabled};
        unsigned n=code,calls=0,expected_calls=0; size_t len=0; uint64_t loss=0; unsigned expected[4]={0};
        for(unsigned i=0;i<6;i++) {
            unsigned a=n%3; n/=3; enum result want;
            if(!enabled)want=DISABLED;
            else if(len==cap){want=FULL;loss++;}
            else {expected_calls++; if(a==2){want=INVALID;loss++;}else{want=RECORDED;expected[len++]=a;}}
            CHECK(record(&c,a,&calls)==want); CHECK(c.len==len && c.lost==loss && calls==expected_calls);
            for(size_t j=0;j<len;j++) { CHECK(slots[j][0]==1 && slots[j][1]==4); CHECK(get64(slots[j]+8)==7 && get64(slots[j]+16)==j && get64(slots[j]+56)==expected[j]); }
            for(size_t j=len;j<5;j++)for(unsigned k=0;k<64;k++)CHECK(slots[j][k]==0xA5);
            steps++;
        }
        cases++;
    }
    uint8_t slot[1][64]; struct capture c={slot,0,0,UINT64_MAX,1}; unsigned calls=0;
    CHECK(record(&c,0,&calls)==FULL && c.lost==UINT64_MAX && calls==0);
    printf("OWNER_CAPTURE_HOST_REFERENCE_PASS cases=%u steps=%u saturation=1\n",cases,steps);
    return 0;
}
