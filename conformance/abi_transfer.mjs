// Export actual reference guest bytes; no host reconstruction of wire records.
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]));
const { memory, emit_record } = instance.exports;
const records = [];
for (const kind of [1, 2, 3, 4]) {
  const offset = emit_record(kind);
  assert.ok(offset > 0 && offset + 64 <= memory.buffer.byteLength);
  records.push(Buffer.from(new Uint8Array(memory.buffer, offset, 64)));
}
writeFileSync(process.argv[3], Buffer.concat(records));
