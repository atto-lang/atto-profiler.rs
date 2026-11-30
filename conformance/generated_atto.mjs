// Requires independently built trusted native attoc. No SKIP fallback.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
const attoc = process.env.ATTOC;
assert.ok(attoc, 'ATTOC must name a trusted native compiler');
const compiler = resolve(attoc);
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const temp = mkdtempSync(join(tmpdir(), 'atto-profile-guest-'));
try {
  const source = spawnSync('cargo', ['run', '--locked', '--quiet', '--example', 'generate_guest'], {
    timeout: 120000, maxBuffer: 1048576,
  });
  assert.ifError(source.error);
  assert.equal(source.status, 0, String(source.stderr));
  const input = join(temp, 'metadata.atto');
  const output = join(temp, 'metadata.wasm');
  writeFileSync(input, source.stdout);
  const compile = spawnSync(compiler, [input, '-o', output], { timeout: 30000, maxBuffer: 1048576 });
  assert.ifError(compile.error);
  assert.equal(compile.status, 0, String(compile.stderr));
  const wasm = readFileSync(output);
  const module = new WebAssembly.Module(wasm);
  assert.deepEqual(WebAssembly.Module.imports(module), []);
  const instance = new WebAssembly.Instance(module);
  const result = instance.exports.main();
  assert.ok(result === 50 || result === 50n, 'wrong metadata result');
  assert.equal(instance.exports.panic_code.value, 0);
  console.log(JSON.stringify({ kind: 'generated_metadata_guest_only',
    source_sha256: sha(source.stdout), compiler_binary_sha256: sha(readFileSync(compiler)),
    wasm_sha256: sha(wasm), result: String(result), node: process.version }));
} finally { rmSync(temp, { recursive: true, force: true }); }
