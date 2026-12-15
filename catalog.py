"""Package the approved blank forms. Never pass a patient document folder."""
from pathlib import Path
import json, base64, secrets
import pymupdf
from pagination import checklist
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

FORMS = [
    ("Donation","Consent for Deceased","Consent for Deceased Organ and Tissue Donation"),
    ("PTC-F4","SLIEBM-PTC-F4 ","Consent for Exenteration and Enucleation"),
    ("TOD-F1","SLIEBM-TOD-F1 ","Cornea Tissue Retrieval Request"),
    ("TOD-F10","SLIEBM-TOD-F10 ","Pre-Ocular Retrieval Checklist"),
    ("TOD-F2","SLIEBM-TOD-F2 ","On-Site HBsAg Qualitative Test Result"),
    ("TOD-F3","SLIEBM-TOD-F3 ","Hemodilution Assessment Worksheet"),
    ("TOD-F4","SLIEBM-TOD-F4 ","Donor Ocular Penlight Examination and Tissue Recovery Record"),
    ("TOD-F5","SLIEBM-TOD-F5 ","Donor Physical Examination"),
    ("TOD-F6","SLIEBM-TOD-F6 ","Donor Checklist"),
    ("TOD-F7","SLIEBM-TOD-F7 ","Tissue Evaluation Worksheet"),
]
def encode(b):
    return base64.b64encode(b).decode()

def package(folder):
    dest=Path("forms")
    dest.mkdir(exist_ok=True)
    manifest=[]
    for code,prefix,title in FORMS:
        path,=folder.glob(prefix+"*.pdf")
        raw=path.read_bytes()
        if code=="TOD-F10":
            raw=checklist(raw)
        pages=[]
        with pymupdf.open(stream=raw,filetype="pdf") as doc:
            for page in doc:
                assert not list(page.annots()) and not list(page.widgets()) and not page.rotation
                pix=page.get_pixmap(matrix=pymupdf.Matrix(2.5,2.5))
                pages.append(dict(w=page.rect.width,h=page.rect.height,img=encode(pix.tobytes("png"))))
        key=secrets.token_bytes(32)
        iv=secrets.token_bytes(12)
        content=json.dumps(dict(pdf=encode(raw),pages=pages)).encode()
        (dest/(code+".bin")).write_bytes(iv+AESGCM(key).encrypt(iv,content,None))
        manifest.append(dict(code=code,title=title,key=encode(key),count=len(pages)))
    return manifest
