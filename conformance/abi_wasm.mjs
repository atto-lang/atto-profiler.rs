// Independent host oracle for a real reference Wasm producer.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]));
const { memory, emit_record } = instance.exports;
const timestamp = 0x0102030405060708n;
for (const kind of [1, 2, 3, 4]) {
  const expected = Buffer.alloc(64);
  expected[0] = 1;
  expected[1] = kind;
  const fields = [1n, BigInt(kind - 1), timestamp, 2n,
    kind <= 2 ? 3n : 0n, kind <= 2 ? 1n : 0n,
    [8n, 0n, 0xffffffffffffffffn, 17n][kind - 1]];
  fields.forEach((v, i) => expected.writeBigUInt64LE(v, 8 + i * 8));
  const offset = emit_record(kind);
  assert.ok(offset > 0 && offset + 64 <= memory.buffer.byteLength);
  const actual = Buffer.from(new Uint8Array(memory.buffer, offset, 64));
  assert.deepEqual(actual, expected);
}
for (const invalid of [0, 5, -1]) assert.equal(emit_record(invalid), 0);
console.log('4 exact wire vectors and 3 invalid kinds passed');
