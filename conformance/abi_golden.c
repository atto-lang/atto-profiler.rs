/* Independent C consumer/producer golden vector; not a compiler backend. */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
static void put64(uint8_t *p, uint64_t v) { for (unsigned i=0;i<8;i++) p[i]=(uint8_t)(v>>(i*8)); }
static uint64_t get64(const uint8_t *p) { uint64_t v=0; for(unsigned i=0;i<8;i++) v|=(uint64_t)p[i]<<(i*8); return v; }
int main(void) {
 uint8_t b[64]={1,1}; const uint64_t fields[7]={1,0,0,2,3,1,8};
 const uint8_t golden[64]={1,1,0,0,0,0,0,0,1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,2,0,0,0,0,0,0,0,3,0,0,0,0,0,0,0,1,0,0,0,0,0,0,0,8,0,0,0,0,0,0,0};
 for(unsigned i=0;i<7;i++)put64(b+8+8*i,fields[i]);
 assert(memcmp(b,golden,64)==0);
 for(unsigned i=0;i<7;i++)assert(get64(b+8+8*i)==fields[i]);
 uint64_t vals[]={0,1,UINT64_MAX,UINT64_C(0x0102030405060708),UINT64_C(0x8000000000000000)};
 for(unsigned i=0;i<sizeof(vals)/sizeof(vals[0]);i++){put64(b,vals[i]);assert(get64(b)==vals[i]);}
 puts("golden 64-byte record and 5 endian boundaries passed");
}
