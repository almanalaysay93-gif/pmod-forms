"""Build encrypted site assets from a local blank DDRF and preview images."""
from pathlib import Path
import secrets, sys, json, base64, hashlib
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from fields import FIELDS
from catalog import package
from pagination import registration
import pymupdf
from ocr import _templates, _ALIASES
import numpy as np

source=Path(sys.argv[1])
keyfile=Path.home()/'PMOD-Forms-access.txt'
if not keyfile.exists():
    with keyfile.open('x') as f:
        f.write(secrets.token_urlsafe(20))
salt,iv=secrets.token_bytes(16),secrets.token_bytes(12)
key=hashlib.pbkdf2_hmac('sha256',keyfile.read_bytes().strip(),salt,600000,32)
def encode(data):
    return base64.b64encode(data).decode()
labels, vectors, ratios=_templates()
document,adjusted=registration((source/'template.pdf').read_bytes(),FIELDS)
with pymupdf.open(stream=document,filetype='pdf') as doc:
    previews=[encode(page.get_pixmap(matrix=pymupdf.Matrix(2,2)).tobytes("png")) for page in doc]
data=dict(fields=adjusted, aliases=_ALIASES, labels=labels, ratios=ratios.tolist(),
          vectors=encode(np.rint(vectors*255).astype('uint8').tobytes()),
          pdf=encode(document),pages=previews)
folder=Path(sys.argv[2])
assert (folder/'DDRF-2.pdf').read_bytes()==(source/'template.pdf').read_bytes()
data['forms']=package(folder)
Path('form.bin').write_bytes(salt+iv+AESGCM(key).encrypt(iv,json.dumps(data).encode(),None))
