// Copy actual Wasm memory, not reconstructed host rows.
import assert from 'node:assert/strict';
import {readFileSync,writeFileSync} from 'node:fs';
const {module,instance}=await WebAssembly.instantiate(readFileSync(process.argv[2]));
assert.deepEqual(WebAssembly.Module.imports(module),[]);
const {memory,emit_counts}=instance.exports;
assert.equal(emit_counts(1),0);
const frames=[];
for(let stage=0;stage<3;stage++){
 const p=emit_counts(stage);
 assert.ok(p>0 && p+64<=memory.buffer.byteLength);
 frames.push(Buffer.from(new Uint8Array(memory.buffer,p,64)));
 assert.equal(emit_counts(stage),0);
}
assert.equal(emit_counts(3),0);
writeFileSync(process.argv[3],Buffer.concat(frames));
