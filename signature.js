"use strict";
const pad = $("signaturePad");
const ink = pad.getContext("2d");
let signature = "", stroke = null, revision = 0;
function signatureChanged(message) {
  revision++;
  $("signatureStatus").textContent = extra && message ? (signature ? "Select Signature and tap the form to place it." : message) : message;
  $("clearSignature").disabled = !signature;
  invalidate();
  if (preview && groups[current]?.page === 2) show(current,true);
}
function resetSignature() {
  stroke = null;
  signature = "";
  ink.clearRect(0,0,pad.width,pad.height);
  $("signatureFile").value = "";
  signatureChanged("");
}
$("clearSignature").onclick = resetSignature;
function point(e) {
  const box = pad.getBoundingClientRect();
  return [(e.clientX-box.left)*pad.width/box.width,(e.clientY-box.top)*pad.height/box.height];
}
pad.onpointerdown = e => {
  if (stroke || e.button !== 0) return;
  pad.setPointerCapture(e.pointerId);
  stroke = e.pointerId;
  ink.beginPath();
  ink.moveTo(...point(e));
  ink.lineWidth = 4;
  ink.lineCap = ink.lineJoin = "round";
  ink.strokeStyle = "#123362";
  revision++;
  invalidate();
};
pad.onpointermove = e => {
  if (e.pointerId !== stroke) return;
  ink.lineTo(...point(e));
  ink.stroke();
};
pad.onlostpointercapture = e => {
  if (stroke !== e.pointerId) return;
  stroke = null;
  if (!ink.getImageData(0,0,pad.width,pad.height).data.some((v,i)=>i%4===3 && v)) return;
  signature = pad.toDataURL();
  signatureChanged("Signature added to page 3.");
};
$("uploadSignature").onclick = () => $("signatureFile").click();
$("signatureFile").onchange = async e => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  const token = ++revision;
  let image;
  try {
    if (!["image/png","image/jpeg"].includes(file.type) || file.size>8*1024*1024) throw Error();
    image = await createImageBitmap(file);
    if (token !== revision) return;
    const scale = Math.min(pad.width/image.width,pad.height/image.height);
    const w=image.width*scale,h=image.height*scale;
    ink.clearRect(0,0,pad.width,pad.height);
    ink.drawImage(image,(pad.width-w)/2,(pad.height-h)/2,w,h);
    signature = pad.toDataURL();
    signatureChanged("Signature added to page 3.");
  } catch {
    if (token === revision) $("signatureStatus").textContent = "Choose a PNG or JPEG up to 8 MB.";
  } finally {image?.close();}
};
function previewSignature() {
  const img = new Image();
  img.src = signature;
  img.alt = "Provider signature";
  Object.assign(img.style,{position:"absolute",left:"6.21%",top:"89.67%",width:"30.23%",height:"5.34%"});
  const label = document.createElement("span");
  label.textContent = "Provider signature";
  Object.assign(label.style,{left:"6.21%",top:"95.4%",fontSize:"1.4cqw"});
  $("marks").append(img,label);
}
