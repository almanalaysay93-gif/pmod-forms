"use strict";
const $ = id => document.getElementById(id);
let fields = [], groups = [], current = 0, preview = false;
let values = {}, photoURL, pending = false, exportFile, timer, serial = 0;
const suggested = new Set();

$("showPassword").onchange = () => {
  $("pass").type = $("showPassword").checked ? "text" : "password";
};
$("login").onsubmit = async event => {
  event.preventDefault();
  const button = event.submitter || $("login").querySelector("button");
  button.disabled = true;
  $("loginError").textContent = "";
  try {
    await api("/login",{password:$("pass").value});
    fields = await api("/fields");
    groups = [];
    for (const f of fields) {
      let group = groups.find(g => g.page === f.page && g.title === f.section);
      if (!group) {
        group = {page:f.page,title:f.section,items:[]};
        groups.push(group);
      }
      group.items.push(f);
    }
    // Share the original PDF cells between both entry points.
    const diagnostics = groups.find(g => g.title === "Other diagnostic tests");
    if (diagnostics) diagnostics.items.push(...fields.filter(f => f.id.startsWith("blood_culture_")));
    groups.sort((a,b) => a.page-b.page);
    $("work").hidden = $("exit").hidden = false;
    $("gate").hidden = true;
    initLibrary();
    clearForm();
  } catch(error) {
    $("loginError").textContent = error.message;
  } finally {
    $("pass").value = "";
    $("pass").type = "password";
    $("showPassword").checked = false;
    button.disabled = false;
  }
};

function removePhoto() {
  serial++;
  if (photoURL) URL.revokeObjectURL(photoURL);
  photoURL = null;
  $("photo").removeAttribute("src");
  $("photo").classList.remove("large");
  $("zoom").textContent = "Zoom photo";
  $("raw").textContent = "";
  $("ocrLine").replaceChildren();
  $("ocrLine").hidden=true;
  $("source").hidden = $("remove").hidden = true;
  $("scan").textContent = "Maximum 12 MB. New photos replace the preview. Entries stay in the form.";
  pending = false;
  update();
}
function clearForm() {
  resetPlacements();
  values = {};
  resetSignature();
  suggested.clear();
  removePhoto();
  invalidate();
  $("ddrfZoom").value="100";
  $("ddrfZoom").oninput();
  if (groups.length) show(0,!extra);
}
function lock(message) { pack = null;
  closeLibrary();
  clearTimeout(timer);
  groups = [];
  fields = [];
  clearForm();
  $("entries").replaceChildren();
  $("marks").replaceChildren();
  $("paper").removeAttribute("src");
  $("work").hidden = $("exit").hidden = true;
  $("gate").hidden = false;
  $("loginError").textContent = message;
  $("pass").focus();
}
async function signOut(message) {
  lock(message);
  try { await api("/logout",{}); }
  catch { $("loginError").textContent = "Draft cleared. Close the browser if the connection failed."; }
}
$("exit").onclick = () => {
  if (confirm("Sign out and clear this draft?")) signOut("");
};
$("reset").onclick = () => {
  if (confirm("Remove the photo and all entries?")) clearForm();
};
window.addEventListener("pagehide", () => lock(""));
function update() {
  const count = extra ? edits.length : Object.keys(values).length;
  $("jump").hidden = !suggested.size;
  $("count").textContent = count+" entries • "+suggested.size+" highlighted suggestions";
  $("save").disabled = $("saveAs").disabled = $("share").disabled = !count || !$("review").checked || pending;
  $("capture").disabled = $("browse").disabled = pending;
}
function invalidate() {
  exportFile = null;
  $("review").checked = false;
  $("status").textContent = "";
  update();
}
$("review").onchange = update;
let lastSuggestion;
$("jump").onclick = () => {
  const list = fields.filter(f => suggested.has(f.id));
  const field = list[(list.findIndex(f => f.id === lastSuggestion)+1)%list.length];
  lastSuggestion = field.id;
  show(groups.findIndex(g => g.items.includes(field)));
  const input = $("entries").querySelectorAll("input")[groups[current].items.indexOf(field)];
  input.focus();
  input.scrollIntoView({block:"center"});
};
function show(index, asPreview = false) {
  current = index;
  preview = asPreview;
  const group = groups[index];
  [...$("pages").children].forEach((button,page) => {
    button.setAttribute("aria-pressed",String(page === group.page));
    button.onclick = () => show(groups.findIndex(g => g.page === page),preview);
  });
  $("sections").replaceChildren();
  groups.forEach((g,i) => {
    if (g.page !== group.page) return;
    const n = g.items.filter(f => suggested.has(f.id)).length;
    $("sections").add(new Option(g.title+(n ? " • "+n+" suggestions" : ""), String(i)));
  });
  $("sections").value = String(index);
  $("prev").disabled = index === 0;
  $("next").disabled = index === groups.length-1;
  $("entries").hidden = preview;
  $("sheet").hidden = !preview;
  $("preview").textContent = preview ? "Guided fields" : "Type on form";
  $("sections").hidden = $("sectionLabel").hidden = $("prev").parentElement.hidden = preview;
  $("paperScale").hidden = $("paperFrame").hidden = !preview;
  $("hint").textContent = preview ? "Tap a highlighted field to type or tick a box. Zoom in for small fields." : "Check highlighted suggestions. Leave unknown fields blank.";
  $("entries").replaceChildren();
  $("marks").replaceChildren();
  if (preview) {
    if (signature && group.page === 2) previewSignature();
    $("paper").src = "data:image/png;base64,"+pack.pages[group.page];
  }
  let culture;
  for (const f of preview ? fields.filter(f=>f.page===group.page) : group.items) {
    const optional = !preview && group.title === "Other diagnostic tests" && f.id.startsWith("blood_culture_");
    if (optional && !culture) {
      culture = document.createElement("details");
      culture.className = "culture";
      const title = document.createElement("summary");
      title.textContent = "Blood culture (optional)";
      const note = document.createElement("small");
      note.textContent = "These entries also appear in Cultural studies on page 3. Enter the shared dates and times there.";
      culture.append(title,note);
      $("entries").append(culture);
    }
    const label = document.createElement("label");
    const input = document.createElement("input");
    input.type = f.type;
    input.autocomplete = "off";
    input.spellcheck = false;
    const check = f.type === "checkbox";
    if (check) {
      label.className = "check";
      input.checked = !!values[f.id];
      label.append(input,f.label);
    } else {
      input.value = values[f.id] || "";
      label.append(f.label,input);
    }
    if (suggested.has(f.id)) label.classList.add("suggested");
    input.dataset.id = f.id;
    if (preview) {
      input.className = "onPaper";
      input.setAttribute("aria-label",f.label);
      input.title=f.label;
      Object.assign(input.style,{left:f.x/5.954+"%",top:f.y/8.42+"%",width:f.w/5.954+"%",height:f.h/8.42+"%"});
      input.classList.toggle("unverified",suggested.has(f.id));
      input.onkeydown=e=>{if(e.key==="Enter" && !e.isComposing) input.blur();};
      $("marks").append(input);
      fitField(input,f);
    }
    input.autocomplete = "off";
    input.oninput = () => {
      if (check && input.checked) {
        const exclusive = [
          ["icu","er","ward"],["male","female"],
          ["single","married","separated","widow","co_habitation"],
          fields.filter(item => item.id.startsWith("abo_")).map(item => item.id)
        ];
        if (/_(yes|no)$/.test(f.id)) {
          const base = f.id.replace(/_(yes|no)$/, "");
          exclusive.push([base+"_yes",base+"_no"]);
        }
        for (const id of exclusive.find(ids => ids.includes(f.id)) || []) {
          if (id === f.id) continue;
          delete values[id];
          const other = $(preview?"marks":"entries").querySelector('[data-id="'+id+'"]');
          if (other) other.checked = false;
        }
      }
      const value = check ? input.checked : input.value;
      if (value) values[f.id] = value;
      else delete values[f.id];
      suggested.delete(f.id);
      label.classList.remove("suggested");
      if (preview) {
        input.classList.remove("unverified");
        fitField(input,f);
        invalidate();
        return;
      }
      const n = group.items.filter(item => suggested.has(item.id)).length;
      $("sections").selectedOptions[0].textContent = group.title+(n ? " • "+n+" suggestions" : "");
      invalidate();
    };
    if (preview) continue;
    if (optional && values[f.id]) culture.open = true;
    (optional ? culture : $("entries")).append(label);
  }
}
$("sections").onchange = () => show(Number($("sections").value));
$("preview").onclick = () => show(current,!preview);
for (const id of ["prev","next"]) $(id).onclick = () => {
  show(current+(id === "next" ? 1 : -1));
  $("sections").focus();
  $("pages").scrollIntoView();
};
$("remove").onclick = removePhoto;
$("zoom").onclick = () => {
  $("zoom").textContent = $("photo").classList.toggle("large") ? "Fit photo" : "Zoom photo";
};
$("capture").onclick = () => $("camera").click();
$("browse").onclick = () => $("upload").click();
$("upload").onchange = $("camera").onchange = async event => {
  const file = event.target.files[0];
  event.target.value = "";
  if (!file) return;
  if (file.size > 12*1024*1024) {
    $("scan").textContent = "Choose a photo under 12 MB.";
    return;
  }
  removePhoto();
  const token = serial;
  photoURL = URL.createObjectURL(file);
  $("photo").src = photoURL;
  $("source").hidden = $("remove").hidden = false;
  pending = true;
  invalidate();
  $("scan").textContent = "Reading printed text…";
  try {
    const result = await api("/ocr",file);
    if (serial !== token) return;
    $("raw").textContent = result.text || "No printed text found.";
    if (extra) { importLines(result.text); return; }
    const added = [];
    for (const f of fields) {
      const candidate = result.values[f.id];
      if (values[f.id] || !candidate || typeof candidate !== (f.type === "checkbox" ? "boolean" : "string")) continue;
      values[f.id] = candidate;
      suggested.add(f.id);
      added.push(f);
    }
    $("scan").textContent = added.length ? added.length+" suggestions added. Check each highlighted entry." : "No new matches. Compare the photo and enter details manually.";
    if (added.length) show(groups.findIndex(g => g.items.includes(added[0])),preview);
  } catch(error) {
    if (serial === token) $("scan").textContent = error.message;
  } finally {
    if (serial === token) {pending = false; invalidate();}
  }
};
$("saveAs").hidden = !window.showSaveFilePicker;
$("save").onclick = $("saveAs").onclick = $("share").onclick = async event => {
  const chooseFolder = event.currentTarget === $("saveAs");
  const share = event.currentTarget === $("share");
  const token = serial;
  const snapshot = JSON.stringify(values);
  const documentVersion = editVersion;
  const signedRevision = revision;
  $("status").textContent = "Preparing PDF…";
  try {
    if (!exportFile) {
      const blob = extra ? await exportOriginal(extra,edits.slice()) : await api("/pdf",{values,reviewed:true});
      if (documentVersion !== editVersion || signedRevision !== revision || serial !== token || snapshot !== JSON.stringify(values) || !$("review").checked) return;
      exportFile = new File([blob],extra ? extra.code+".pdf" : "DDRF.pdf",{type:"application/pdf"});
    }
    if (share) {
      if (!navigator.canShare?.({files:[exportFile]})) throw Error("Sharing unavailable. Use Save PDF and choose your Drive folder.");
      await navigator.share({files:[exportFile]});
      if (serial === token) $("status").textContent = "Check the destination to confirm delivery.";
    } else {
      if (chooseFolder) {
        const handle = await window.showSaveFilePicker({
          suggestedName:exportFile.name, types:[{description:"PDF document",accept:{"application/pdf":[".pdf"]}}]
        });
        if (serial !== token || !exportFile || !$("review").checked) return;
        const writer = await handle.createWritable();
        await writer.write(exportFile);
        await writer.close();
        $("status").textContent = "PDF saved. Check Drive sync if you selected a synced folder.";
        return;
      }
      const link = document.createElement("a");
      link.href = URL.createObjectURL(exportFile);
      link.download = exportFile.name;
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href),30000);
      $("status").textContent = "Download requested. Check the saved PDF.";
    }
  } catch(error) {
    if (serial === token) $("status").textContent = error.name === "AbortError" ? "Export canceled. Your entries are unchanged." : error.message;
  }
};





const measureField=document.createElement("canvas").getContext("2d");
function fitField(el,f){
  if (f.type==="checkbox") return;
  measureField.font="100px Arial";
  const width=measureField.measureText(el.value).width/100;
  el.style.fontSize=Math.max(4,Math.min(10,f.h/1.38,f.w/(width||1)))/5.954+"cqw";
}
$("ddrfZoom").oninput=()=>{
  $("ddrfScale").textContent=$("ddrfZoom").value+"%";
  $("sheet").style.width=$("ddrfZoom").value+"%";
};
