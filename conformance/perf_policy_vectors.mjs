// Shared scalar-policy vectors: independent oracle, not a compiler test.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const MAX=(1n<<63n)-1n, MIN=-(1n<<63n), CAP=65536n, DROP=2147483647n;
const text=readFileSync(new URL('./perf_policy_vectors.tsv',import.meta.url),'utf8');
const names={sample:'perf_should_sample',probe:'perf_valid_probe',duration:'perf_duration_ns',admit:'perf_can_record',drop:'perf_next_dropped'};
const arity={sample:2,probe:1,duration:2,admit:3,drop:1};
function scalar(s){
 if(s==='true'||s==='false')return s==='true';
 assert.match(s,/^-?(0|[1-9][0-9]*)$/);
 const v=BigInt(s);assert.ok(v>=MIN&&v<=MAX);return v;
}
function oracle(op,a){
 const [x,y,z]=a;
 switch(op){
  case 'sample':return x>=0n&&y>=1n&&y<=CAP&&x%y===0n;
  case 'probe':return x>=1n&&x<=DROP;
  case 'duration':return x<=0n||y<x?0n:y-x;
  case 'admit':return x&&z>=1n&&z<=CAP&&y>=0n&&y<z;
  case 'drop':return x<0n?0n:x>=DROP?DROP:x+1n;
  default:throw new Error('unknown operation');
 }
}
const rows=text.split('\n').filter(l=>l&&!l.startsWith('#'));
const seen=new Set();
const bodies=[];
for(const [i,line] of rows.entries()){
 const parts=line.split('|');assert.equal(parts.length,3);
 const [op,args,want]=parts;
 assert.ok(Object.hasOwn(names,op));
 assert.ok(!seen.has(op+'|'+args));seen.add(op+'|'+args);
 const values=args.split(',').map(scalar);assert.equal(values.length,arity[op]);
 values.forEach((v,j)=>assert.equal(typeof v,op==='admit'&&j===0?'boolean':'bigint'));
 assert.equal(oracle(op,values),scalar(want));
 const result=scalar(want);
 assert.equal(typeof result,op==='duration'||op==='drop'?'bigint':'boolean');
 const call=names[op]+'('+args.replaceAll(',',', ')+')';
 const bad=typeof result==='boolean'?(result?'!'+call:call):call+' != '+want;
 bodies.push('  if '+bad+' then return '+(i+1)+'; fi');
}
assert.equal(rows.length,53);
// Compiler consumers may adapt only the test-driver syntax and use their
// original policy implementations. The first failed case returns its row.
if(process.argv.includes('--emit-atto')){
 console.log('pub fnc main(): int {\n'+bodies.join('\n')+'\n  return 0;\n}');
}else console.log(rows.length+' fixed scalar policy vectors agree with BigInt oracle; no guest executed');
