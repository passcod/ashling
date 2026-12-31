// Stands in for the browser's runtime with the one for Node, and the 32-bit build.
import * as real from "onnxruntime-node"; import fs from "node:fs";
export class Tensor { constructor(type,data,dims){this.type=type;this.data=data;this.dims=dims;} dispose(){} }
const f=new Float32Array(1), u=new Uint32Array(f.buffer);
const half=(x)=>{f[0]=x;const w=u[0],s=(w>>>16)&0x8000,e=((w>>>23)&255)-112;return e<=0?s:e>=31?s|0x7bff:s|(e<<10)|((w&0x7fffff)>>>13);};
export const env={wasm:{},webgpu:{device:Promise.resolve(undefined)}};
export const InferenceSession={create:async()=>{
  const s=await real.InferenceSession.create(process.env.DECODER,{graphOptimizationLevel:"all"});
  return {inputMetadata:s.inputMetadata,release:()=>s.release(),run:async(feeds)=>{
    const given={}; for(const [k,t] of Object.entries(feeds)) given[k]=t instanceof Tensor?new real.Tensor(t.type==="float16"?"float32":t.type,t.type==="float16"?new Float32Array(0):t.data,t.dims):t;
    const out=await s.run(given); const l=out.logits.data, h=new Uint16Array(l.length); for(let i=0;i<l.length;i++) h[i]=half(l[i]);
    return {...out,logits:new Tensor("float16",h,out.logits.dims)};
  }};
}};
