// Abstract sequentially consistent transition model; not a Rust or weak-memory proof.
// One-shot producers, capacities 0..4, all 16 validity masks, no concurrent snapshot.
function verifyRecorder(mutation = "none") {
  let states = 0, edges = 0, terminals = 0;
  for (let capacity = 0; capacity <= 4; capacity++) {
    for (let validMask = 0; validMask < 16; validMask++) {
      // Four one-shot producers. Phases: new, loaded, reserved, accepted, rejected.
      const initial = {next:0,loss:false,p:Array.from({length:4},()=>[0,-1]),owner:Array(capacity).fill(-1),published:Array(capacity).fill(false)};
      const seen = new Set(), work = [initial];
      while(work.length) {
        const s=work.pop(), key=JSON.stringify(s);
        if(seen.has(key)) continue;
        seen.add(key); states++;
        const bad = (message) => {throw new Error(`${mutation}: capacity=${capacity} validMask=${validMask} ${message} ${key}`)};
        if(s.next<0 || s.next>capacity) bad("capacity");
        const reserved=s.p.filter(([phase])=>phase===2||phase===3);
        if(reserved.length!==s.next) bad("reservation conservation");
        if(new Set(reserved.map(([,n])=>n)).size!==reserved.length) bad("unique reservation");
        for(let n=0;n<capacity;n++){
          const i=s.owner[n];
          if((n<s.next)!==(i!==-1)) bad("dense prefix");
          if(i!==-1 && (s.p[i][1]!==n || ![2,3].includes(s.p[i][0]))) bad("slot ownership");
          if(s.published[n] !== (i!==-1 && s.p[i][0]===3)) bad("publication ownership");
        }
        if(s.loss!==s.p.some(([phase])=>phase===4)) bad("sticky loss");
        if(s.p.every(([phase])=>phase===3||phase===4)){
          terminals++;
          if(s.p.filter(([phase])=>phase===3).length!==s.next || s.published.slice(0,s.next).some(v=>!v)) bad("quiescent publication");
          continue;
        }
        for(let i=0;i<4;i++){
          const [phase,n]=s.p[i];
          if(phase===3||phase===4) continue;
          const t=JSON.parse(key);
          const reject=()=>{t.p[i]=[4,-1];t.loss=mutation!=="lost_rejection";};
          if(phase===0){
            if(!(validMask&(1<<i))||s.next>=capacity) reject();
            else t.p[i]=[1,s.next];
          }else if(phase===1){
            if(n!==s.next && mutation!=="stale_cas") reject();
            else {t.next++;t.owner[n]=i;t.p[i]=[2,n];if(mutation==="early_publish")t.published[n]=true;}
          }else if(phase===2){
            t.published[n]=true;t.p[i]=[3,n];
          }
          edges++;work.push(t);
        }
      }
    }
  }
  return {states,edges,terminals};
}
console.log(JSON.stringify(verifyRecorder()));
for (const mutation of ["stale_cas","early_publish","lost_rejection"]) {
  let witness;
  try { verifyRecorder(mutation); } catch (error) { if (!String(error).includes("capacity=")) throw error; witness=String(error); }
  if (!witness) throw new Error("negative control survived: "+mutation);
  console.log(witness);
}
