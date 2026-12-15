"""Write synthetic encrypted bundles for Rust tests. Never uses the real access file.

Run from this folder: python make_fixtures.py
Password for the fixtures is TEST_PASSWORD below.
"""
from pathlib import Path
import base64, hashlib, json, secrets

import pymupdf
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

TEST_PASSWORD = b"test-password"
ROUNDS = 600000
HERE = Path(__file__).resolve().parent


def encode(data: bytes) -> str:
    return base64.b64encode(data).decode()


def blank_pdf() -> bytes:
    doc = pymupdf.open()
    for _ in range(3):
        page = doc.new_page(width=612, height=792)
        page.insert_text((72, 100), "TEST FORM", fontsize=12)
    return doc.tobytes()


def pages_png(pdf: bytes):
    out = []
    with pymupdf.open(stream=pdf, filetype="pdf") as doc:
        for page in doc:
            pix = page.get_pixmap(matrix=pymupdf.Matrix(1, 1))
            out.append(dict(w=page.rect.width, h=page.rect.height, img=pix.tobytes("png")))
    return out


def main():
    pdf = blank_pdf()
    pages = pages_png(pdf)

    # Approved form bundle: forms/TEST-1.bin.
    form_key = secrets.token_bytes(32)
    form_iv = bytes(range(12))
    form_content = json.dumps(dict(
        pdf=encode(pdf),
        pages=[dict(w=p["w"], h=p["h"], img=encode(p["img"])) for p in pages],
    )).encode()
    (HERE / "forms").mkdir(exist_ok=True)
    (HERE / "forms" / "TEST-1.bin").write_bytes(form_iv + AESGCM(form_key).encrypt(form_iv, form_content, None))

    # Main pack: form.bin.
    labels = ["A", "B"]
    vectors = bytes((i * 7) % 256 for i in range(2 * 432))
    data = dict(
        fields=[
            dict(id="donor_name", label="Donor name", page=0, section="Donor", x=72.0, y=120.0, w=200.0, h=12.0, type="text"),
            dict(id="female", label="Female", page=0, section="Donor", x=72.0, y=150.0, w=6.0, h=6.0, type="checkbox"),
        ],
        aliases={"donor_name": ["patient name"]},
        labels=labels,
        ratios=[0.5, 1.0],
        vectors=encode(vectors),
        pdf=encode(pdf),
        pages=[encode(p["img"]) for p in pages],
        forms=[dict(code="TEST-1", title="Test form", key=encode(form_key), count=len(pages))],
    )
    salt = bytes(range(16))
    iv = bytes(range(100, 112))
    key = hashlib.pbkdf2_hmac("sha256", TEST_PASSWORD, salt, ROUNDS, 32)
    (HERE / "form.bin").write_bytes(salt + iv + AESGCM(key).encrypt(iv, json.dumps(data).encode(), None))
    (HERE / "template.pdf").write_bytes(pdf)
    print("wrote fixtures to", HERE)


if __name__ == "__main__":
    main()
