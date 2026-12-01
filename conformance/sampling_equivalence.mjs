// Host mathematical model of the two source policy algorithms, not Atto execution.
import assert from 'node:assert/strict';
const MAX = (1n << 63n) - 1n;
const MIN = -(1n << 63n);
const CAP = 65536n;
function binaryReduction(key, divisor) {
  if (key < 0n || divisor < 1n || divisor > CAP) return false;
  if (divisor === 1n || key === 0n) return true;
  if (key < divisor) return false;
  let step = divisor, remaining = key, iterations = 0;
  while (step <= key / 2n) {
    step += step;
    assert.ok(step <= MAX && ++iterations <= 63);
  }
  while (step >= divisor) {
    if (remaining >= step) remaining -= step;
    assert.ok(remaining >= 0n && ++iterations <= 126);
    step /= 2n;
  }
  return remaining === 0n;
}
function quotient(key, divisor) {
  if (key < 0n || divisor < 1n || divisor > CAP) return false;
  const product = (key / divisor) * divisor;
  assert.ok(product >= 0n && product <= key && product <= MAX);
  return product === key;
}
let cases = 0;
function check(key, divisor) {
  const expected = key >= 0n && divisor >= 1n && divisor <= CAP && key % divisor === 0n;
  assert.equal(binaryReduction(key, divisor), expected);
  assert.equal(quotient(key, divisor), expected);
  ++cases;
}
for (let d = 1n; d <= CAP; ++d) {
  const multiple = MAX - MAX % d;
  for (const k of [MIN, -1n, 0n, d-1n, d, d+1n, multiple-1n, multiple, MAX]) check(k, d);
}
for (const d of [MIN, -1n, 0n, CAP+1n, MAX])
  for (const k of [MIN, -1n, 0n, 1n, MAX]) check(k, d);
assert.equal(cases, 589849);
console.log(`${cases} bounded sampling comparisons passed; no Atto guest executed`);
