"use strict";
let pack;
function decode(s) {
  return Uint8Array.from(atob(s), c=>c.charCodeAt(0));
}
async function api(path, body) {
  if (path==="/logout") {pack=null; return;}
  if (path==="/login") {
    const res=await fetch("form.bin?access=" + Date.now(), {cache: "no-store"});
    if(!res.ok) throw Error("Could not load the form. Reload the page.");
    const data=new Uint8Array(await res.arrayBuffer());
    const secret=await crypto.subtle.importKey("raw",new TextEncoder().encode(body.password.trim()),"PBKDF2",false,["deriveKey"]);
    const key=await crypto.subtle.deriveKey({name:"PBKDF2",salt:data.slice(0,16),hash:"SHA-256",iterations:600000},secret,{name:"AES-GCM",length:256},false,["decrypt"]);
    try {
      const plain=await crypto.subtle.decrypt({name:"AES-GCM",iv:data.slice(16,28)},key,data.slice(28));
      pack=JSON.parse(new TextDecoder().decode(plain));
      pack.vectors=decode(pack.vectors);
    } catch {throw Error("Cannot unlock form. Check the coordinator password.");}
  }
  if(!pack) throw Error("Please sign in.");
  clearTimeout(timer);
  timer=setTimeout(()=>signOut("Session expired. Sign in again."),1800000);
  if(path==="/fields") return pack.fields;
  if(path==="/pdf") return createPDF({...body.values},signature);
  if(path==="/ocr") return scan(body);
}
async function createPDF(values,signatureData) {
  const doc=await PDFLib.PDFDocument.load(decode(pack.pdf));
  const font=await doc.embedFont(PDFLib.StandardFonts.Helvetica);
  const pages=doc.getPages();
  const color=PDFLib.rgb(.03,.11,.23);
  for(const f of fields) {
    if(!values[f.id]) continue;
    const p=pages[f.page], x=f.x, y=p.getHeight()-f.y;
    if(f.type==="checkbox") {
      for(const d of [0,6]) p.drawLine({start:{x:x+d,y},end:{x:x+6-d,y:y-6},thickness:1,color});
      continue;
    }
    const text=values[f.id].trim();
    if(!text) continue;
    let len;
    try {len=font.widthOfTextAtSize(text,1);}
    catch {throw Error("Use standard Latin characters in "+f.label);}
    const size=Math.min(10,f.h/1.38,f.w/len);
    if(size<4) throw Error("Shorten the entry for "+f.label);
    p.drawText(text,{x,y:y-f.h/2-size*.39,size,font,color});
  }
  if (signatureData) {
    const image = await doc.embedPng(signatureData);
    pages[2].drawImage(image,{x:37,y:42,width:180,height:45});
    pages[2].drawText("Provider signature",{x:37,y:31,size:8,font,color});
  }
  return new Blob([await doc.save()],{type:"application/pdf"});
}

function runs(bits) {
  const spans=[];
  for(let i=0;i<bits.length;) {
    if(!bits[i]) {i++;continue;}
    const start=i++;
    while(bits[i]) i++;
    spans.push([start,i]);
  }
  return spans;
}
function readGlyph(mask,W,x,y,w,h) {
  const vec=new Float32Array(432);
  let norm=0;
  for(let v=0;v<24;v++) for(let u=0;u<18;u++) {
    let sum=0;
    for(let a=0;a<3;a++) for(let b=0;b<3;b++)
      sum+=mask[(y+Math.floor((v+(a+.5)/3)*h/24))*W+x+Math.floor((u+(b+.5)/3)*w/18)];
    vec[v*18+u]=sum;
    norm+=sum*sum;
  }
  const scale=255*Math.sqrt(norm), ratio=Math.log(w/h);
  let best=.77, answer="?";
  for(let i=0;i<pack.labels.length;i++) {
    const penalty=.16*Math.abs(pack.ratios[i]-ratio);
    if(1.02-penalty<best) continue;
    let dot=0;
    for(let j=0;j<432;j++) dot+=vec[j]*pack.vectors[i*432+j];
    const score=dot/scale-penalty;
    if(score>best) {best=score;answer=pack.labels[i];}
  }
  return answer;
}
async function scan(file) {
  let img;
  try {img=await createImageBitmap(file);}
  catch {throw Error("Use a clear JPEG or PNG photo.");}
  const canvas=document.createElement("canvas"), scale=Math.min(1,2600/Math.max(img.width,img.height));
  const W=canvas.width=Math.max(1,Math.round(img.width*scale)), H=canvas.height=Math.max(1,Math.round(img.height*scale));
  const ctx=canvas.getContext("2d");
  ctx.fillStyle="white";ctx.fillRect(0,0,W,H);ctx.drawImage(img,0,0,W,H);img.close();
  const pixels=ctx.getImageData(0,0,W,H).data;
  ctx.filter="blur(9px)";ctx.drawImage(canvas,0,0);
  const avg=ctx.getImageData(0,0,W,H).data;
  const mask=new Uint8Array(W*H),rows=new Uint8Array(H);
  for(let i=0;i<mask.length;i++) {
    const k=i*4;
    if(pixels[k+1]+22<avg[k+1]) {mask[i]=1;rows[Math.floor(i/W)]=1;}
  }
  const lines=[];
  let count=0;
  for(const [top,end] of runs(rows)) {
    const height=end-top;
    if(height<8||height>180) continue;
    const cols=new Uint8Array(W);
    for(let y=top;y<end;y++) for(let x=0;x<W;x++) cols[x]|=mask[y*W+x];
    let line="",last=0;
    for(const [x,r] of runs(cols)) {
      const w=r-x;
      let y0=end,y1=top,n=0;
      for(let y=top;y<end;y++) for(let u=x;u<r;u++) if(mask[y*W+u]) {
        y0=Math.min(y0,y);y1=y+1;n++;break;
      }
      const h=y1-y0;
      if(line && x-last>=height*.36) line+=" ";
      if(h<height*.35) line+=w>h*1.6?"-":h>w*1.45?",":".";
      else if(w<height*.28 && n/h<.58) line+=":";
      else line+=readGlyph(mask,W,x,y0,w,h);
      last=r;
      if(++count%100===0) await new Promise(resolve=>setTimeout(resolve,0));
      if(count>=3500) break;
    }
    if(line) lines.push(line);
    if(count>=3500) break;
  }
  return {text:lines.join("\n"),values:matchLines(lines)};
}
function matchLines(lines) {
  const key=s=>s.toUpperCase().replace(/[^A-Z0-9]/g,"").replace(/0/g,"O").replace(/[1L]/g,"I");
  const lookup=new Map(), candidates=new Map();
  for(const f of fields.filter(f=>f.type==="text")) {
    for(const s of [f.id,f.label,f.id.replace(/_1$/,""),...(pack.aliases[f.id]||[])]) {
      const k=key(s);
      if(!lookup.has(k)) lookup.set(k,new Set());
      lookup.get(k).add(f.id);
    }
  }
  for(const line of lines) {
    const parts=line.match(/^([^:]+?)\s*:\s*(.+)$/)||line.match(/^(.+?)\s+([0-9].*)$/);
    if(!parts||line.includes("?")) continue;
    const ids=lookup.get(key(parts[1]));
    if(ids?.size!==1) continue;
    const [id]=ids;
    let value=parts[2].trim();
    if(/^(age)$|_1$|date|time/.test(id)) {
      value=value.replace(/[Oo]/g,"0").replace(/[lI]/g,"1");
      if(!/^[0-9.:/-]+$/.test(value)) continue;
    }
    if(!candidates.has(id)) candidates.set(id,new Set());
    candidates.get(id).add(value);
  }
  return Object.fromEntries([...candidates].filter(([,v])=>v.size===1).map(([k,v])=>[k,[...v][0]]));
}
