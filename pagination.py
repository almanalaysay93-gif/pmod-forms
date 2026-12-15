"""Keep section headers and their rows together in the approved PDF revisions."""
from collections import Counter
from hashlib import sha256
import pymupdf as pdf

# Coordinates in PDF points from the top of each source page.
CLINICAL = 799.0
TABLE = 728.35
END = 808.8
START = 50.03
TOP = 31
SCALE = (750 - TOP) / (END - TABLE + 750 - START)


def strip(target, source, number, top, bottom, y, scale=1):
    """Copy a vector strip. Remove content outside it from text extraction too."""
    with pdf.open() as piece:
        piece.insert_pdf(source, from_page=number, to_page=number)
        page = piece[0]
        region = pdf.Rect(0, top, page.rect.width, bottom)
        page.clip_to_rect(region)
        dest = pdf.Rect(0, y, page.rect.width, y + region.height * scale)
        target.show_pdf_page(dest, piece, 0, clip=region, keep_proportion=False)


def words(doc):
    return Counter(w[4] for page in doc for w in page.get_text("words"))


def registration(raw, fields):
    if sha256(raw).hexdigest() != "c4f378126285605a9e91b6221c660129a2d82894e6f53025b9cd02f71211ca28":
        raise ValueError("Review DDRF page coordinates for this new source revision.")
    with pdf.open(stream=raw, filetype="pdf") as src, pdf.open() as out:
        assert len(src)==3 and src[0].search_for("CLINICAL PROFILE")
        def blank():
            return out.new_page(width=src[0].rect.width,height=src[0].rect.height)
        strip(blank(),src,0,0,CLINICAL,0)
        page=blank()
        strip(page,src,0,798.6,812.6,START-14)
        strip(page,src,1,START,TABLE,START)
        page.draw_line((30.4,TABLE),(565.2,TABLE),width=.4)
        page=blank()
        strip(page,src,1,TABLE,END,TOP,SCALE)
        strip(page,src,2,START,750.1,TOP+(END-TABLE)*SCALE,SCALE)
        assert words(src)==words(out), (words(src)-words(out),words(out)-words(src))
        assert out[1].search_for("CLINICAL PROFILE") and out[2].search_for("Hematology")
        result=out.tobytes(garbage=4,deflate=True)
    adjusted=[]
    for f in fields:
        f=f.copy()
        if f["page"]==1 and f["y"]>=TABLE:
            offset=f["y"]-TABLE
        elif f["page"]==2:
            offset=END-TABLE+f["y"]-START
        else:
            adjusted.append(f)
            continue
        f.update(page=2,y=TOP+offset*SCALE,h=f["h"]*SCALE)
        adjusted.append(f)
    return result,adjusted


def checklist(raw):
    if sha256(raw).hexdigest() != "0be570ab97346467f95c04876c9720614b64e9a8d04b094360534cea39ad7737":
        raise ValueError("Review TOD-F10 date coordinates for this new source revision.")
    with pdf.open(stream=raw,filetype="pdf") as src, pdf.open() as out:
        assert len(src)==2 and src[1].search_for("Page 2 of 1")
        out.insert_pdf(src,from_page=0,to_page=0)
        strip(out[0],src,1,84.98,97,790.06)
        assert len(out[0].search_for("Date:"))==len(src[0].search_for("Date:"))+2
        return out.tobytes(garbage=4,deflate=True)
