"use strict";
let extra=null, edits=[], historyStack=[], sheetIndex=0, mode="text", editVersion=0, loadId=0;
const picker=$("formPicker");
const initialTitle=$("formTitle").textContent;
const signatureHelp=$("signatureSection").querySelector("small");
const defaultHelp=signatureHelp.textContent;

function initLibrary(){
  picker.replaceChildren(new Option("DDRF · "+initialTitle,""));
  for(const f of pack.forms) picker.add(new Option(f.code+" · "+f.title,f.code));
  picker.value="";
  displayForm();
}
function closeLibrary(){
  loadId++; $("work").inert=false;
  extra=null;
  picker.replaceChildren();
  picker.disabled=false;
  $("loadState").textContent="";
  $("backgroundPage").removeAttribute("src");
  $("pageList").replaceChildren();
}
function displayForm(){
  $("formTitle").textContent=extra?.title || initialTitle;
  $("ddrfPanel").hidden=!!extra;
  $("placement").hidden=!extra;
  $("signatureSection").querySelector("h2").textContent=extra?"Signature (optional)":"Provider signature (optional)";
  signatureHelp.textContent=extra?"Draw or upload a signature. Select Signature and tap the correct line. Use Erase to remove a placed signature.":defaultHelp;
  $("pageList").replaceChildren();
  if(!extra) {
    $("backgroundPage").removeAttribute("src");
    return;
  }
  extra.pages.forEach((page,i)=>{
    const b=document.createElement("button");
    b.textContent="Page "+(i+1)+" of "+extra.pages.length;
    b.onclick=()=>switchPage(i);
    $("pageList").append(b);
  });
}
picker.onchange=async()=>{
  const previous=extra?.code || "";
  if((edits.length||Object.keys(values).length||signature||photoURL) &&
      !confirm("Switch forms and clear this draft? Save your PDF first if you need a copy.")){
    picker.value=previous;
    return;
  }
  const id=++loadId;
  const form=pack.forms.find(f=>f.code===picker.value);
  picker.disabled=true;
  $("loadState").textContent="Opening form…";
  $("work").inert=true;
  clearTimeout(timer);
  timer=setTimeout(()=>signOut("Session expired. Sign in again."),1800000);
  try{
    let next=null;
    if(form){
      const res=await fetch("forms/"+form.code+".bin?version="+Date.now(),{cache:"no-store"});
      if(!res.ok) throw Error();
      const bytes=new Uint8Array(await res.arrayBuffer());
      const key=await crypto.subtle.importKey("raw",decode(form.key),"AES-GCM",false,["decrypt"]);
      const data=await crypto.subtle.decrypt({name:"AES-GCM",iv:bytes.slice(0,12)},key,bytes.slice(12));
      next={...JSON.parse(new TextDecoder().decode(data)),code:form.code,title:form.title};
    }
    if(id!==loadId) return;
    extra=next;
    displayForm();
    clearForm();
    $("loadState").textContent="";
  }catch{
    if(id!==loadId) return;
    picker.value=previous;
    $("loadState").textContent="Could not open the form. Check your connection and try again.";
  }finally{
    if(id===loadId){picker.disabled=false;$("work").inert=false;}
  }
};
function resetPlacements(){
  edits=[]; historyStack=[]; editVersion++;

  $("textSize").value="10";
  $("placed").replaceChildren();
  $("undoMark").disabled=true;
  $("magnify").value="100";
  $("magnify").oninput();
  if(extra){switchPage(0);chooseMode("text");}
}
function switchPage(i){
  sheetIndex=i;
  $("backgroundPage").src="data:image/png;base64,"+extra.pages[i].img;
  [...$("pageList").children].forEach((btn,n)=>btn.setAttribute("aria-pressed",String(n===i)));
  $("scrollPage").scrollTo(0,0);
  paint();
}
function chooseMode(next){
  mode=next;
  $("original").classList.toggle("textMode",mode==="text");
  for(const b of $("tools").children) b.setAttribute("aria-pressed",String(b.dataset.mode===mode));
  $("typing").hidden=mode!=="text";
  $("placeHint").textContent={
    text:"Tap the page to type. Select existing text to edit it. Press Enter to finish or Esc to cancel.",
    check:"Tap the center of each box you want to mark.",
    sign:"Draw or upload a signature first. Then tap the center of the signature line.",
    erase:"Tap an entry or signature to remove it."
  }[mode];
}
for(const b of $("tools").children) b.onclick=()=>chooseMode(b.dataset.mode);
$("magnify").oninput=()=>{
  $("scaleLabel").textContent=$("magnify").value+"%";
  $("original").style.width=$("magnify").value+"%";
};
function importLines(text){
  const select=$("ocrLine");
  select.replaceChildren(new Option("Choose scanned text to place…",""));
  for(const line of text.split("\n").filter(s=>s.trim())) select.add(new Option(line,line));
  select.hidden=select.length<2;
  $("scan").textContent=select.hidden?"No text found. Enter values manually.":"Select a line, tap the form and correct the text there.";
}
$("ocrLine").onchange=()=>{
  chooseMode("text");
  $("placeHint").textContent="Tap the form to insert the selected line.";
  $("original").scrollIntoView({block:"center"});
};
function paint(){
  const page=extra.pages[sheetIndex];
  $("placed").replaceChildren();
  for(const m of edits.filter(a=>a.page===sheetIndex)) paintEntry(m,page);
}
function paintEntry(m,page){
    const el=document.createElement(m.image?"img":"span");
    if(m.image){el.src=m.image;el.alt="Signature";}
    else el.textContent=m.text;
    Object.assign(el.style,{left:100*m.x/page.w+"%",top:100*m.y/page.h+"%",
      width:100*m.w/page.w+"%",height:100*m.h/page.h+"%",fontSize:100*m.h/page.w+"cqw"});
    if(!m.image && !m.check){
      el.className="editable";
      el.tabIndex=0;
      el.setAttribute("role","button");
      el.onkeydown=e=>{if(e.key==="Enter")el.click();};
    }
    el.onclick=e=>{
      e.stopPropagation();
      if(mode==="text" && !m.image && !m.check){openEditor(m,el);return;}
      if(mode!=="erase"){$("placeHint").textContent="Select Erase to remove this entry.";return;}
      change(edits.filter(item=>item!==m));
    };
    $("placed").append(el);
}
function change(next,repaint=true){
  historyStack.push({items:edits,page:sheetIndex});
  if(historyStack.length>60) historyStack.shift();
  edits=next;editVersion++;
  $("undoMark").disabled=false;
  invalidate();if(repaint)paint();
}
$("undoMark").onclick=()=>{
  const prev=historyStack.pop();
  if(!prev)return;
  edits=prev.items;editVersion++;
  $("undoMark").disabled=!historyStack.length;
  invalidate();switchPage(prev.page);
};
$("original").onclick=e=>{
  if(!extra||mode==="erase")return;
  const page=extra.pages[sheetIndex], box=$("original").getBoundingClientRect();
  const x=(e.clientX-box.left)*page.w/box.width,y=(e.clientY-box.top)*page.h/box.height;
  if(mode==="text"){
    const h=Number($("textSize").value);
    const text=$("ocrLine").value;
    $("ocrLine").value="";
    openEditor({page:sheetIndex,x:Math.min(x,page.w-12),y:Math.max(0,Math.min(y-h/2,page.h-h)),h,text});
    return;
  }
  const entry={page:sheetIndex};
  if(mode==="sign"){
    if(!signature){$("signatureSection").scrollIntoView({block:"center"});return;}
    Object.assign(entry,{image:signature,w:100,h:25,x:x-50,y:y-25});
  }else{
    Object.assign(entry,{text:"X",check:true,w:6,h:8,x:x-3,y:y-4});
  }
  if(entry.x<0||entry.y<0||entry.x+entry.w>page.w||entry.y+entry.h>page.h){
    $("placeHint").textContent="Entry exceeds the page. Move it inward or use smaller text.";return;
  }
  change([...edits,entry]);

  chooseMode(mode);
};
const measureText=document.createElement("canvas").getContext("2d");
function openEditor(item,existing){
  const page=extra.pages[sheetIndex];
  const input=document.createElement("input");
  input.type="text";
  input.autocomplete="off";
  input.spellcheck=false;
  input.id="inlineText";
  input.setAttribute("aria-label","Type on form");
  input.value=item.text;
  if(existing) existing.hidden=true;
  const limit=page.w-item.x;
  Object.assign(input.style,{left:100*item.x/page.w+"%",top:100*item.y/page.h+"%",
    height:100*item.h/page.h+"%",fontSize:100*item.h/page.w+"cqw"});
  measureText.font="100px Arial";
  const width=()=>measureText.measureText(input.value).width*item.h/100;
  function resize(){
    input.style.width=100*Math.min(limit,Math.max(45,width()+8))/page.w+"%";
  }
  let cancel=false;
  input.onclick=e=>e.stopPropagation();
  input.oninput=resize;
  input.onkeydown=e=>{
    if(e.isComposing)return;
    if(e.key==="Escape"||e.key==="Enter"){
      e.preventDefault();
      cancel=e.key==="Escape";
      input.blur();
    }
  };
  input.onblur=()=>{
    input.onblur=null;
    input.remove();
    if(existing)existing.hidden=false;
    if(cancel||!extra||item.page!==sheetIndex||(existing && input.value===item.text))return;
    const text=input.value;
    if(!existing&&!text.trim())return;
    const factor=Math.min(1,limit/(width()||1));
    const next={...item,text,h:item.h*factor,w:Math.min(limit,width())};
    const items=existing ? edits.filter(m=>m!==item) : edits.slice();
    if(text.trim())items.push(next);
    change(items,false);
    if(existing)existing.remove();
    if(text.trim())paintEntry(next,page);
  };
  $("placed").append(input);
  resize();
  input.focus({preventScroll:true});
  if(existing || item.text)input.select();
}
async function exportOriginal(form,items){
  const pdf=await PDFLib.PDFDocument.load(decode(form.pdf),{updateMetadata:false});
  const pages=pdf.getPages(),font=await pdf.embedFont(PDFLib.StandardFonts.Helvetica);
  for(const item of items){
    const page=pages[item.page],x=item.x,y=page.getHeight()-item.y;
    if(item.image) page.drawImage(await pdf.embedPng(item.image),{x,y:y-item.h,width:item.w,height:item.h});
    else{
      try{
        const size=Math.min(item.h,(page.getWidth()-x)/font.widthOfTextAtSize(item.text,1));
        page.drawText(item.text,{x,y:y-.84*item.h,size,font,color:PDFLib.rgb(.03,.11,.23)});
      }catch{throw Error("Use Latin characters and standard punctuation on page "+(item.page+1)+".");}
    }
  }
  return new Blob([await pdf.save()],{type:"application/pdf"});
}

