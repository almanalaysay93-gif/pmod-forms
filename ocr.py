"""Local template OCR for clean, horizontal, labeled print. No patient cache."""
import re
import string
from functools import lru_cache

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont


def _feature(mask):
    h, w = mask.shape
    vec = cv2.resize(mask, (18, 24), interpolation=cv2.INTER_AREA).astype('float32').ravel()
    return vec / max(1, np.linalg.norm(vec)), np.log(w / h)


@lru_cache(maxsize=1)
def _templates():
    labels, vectors, ratios = [], [], []
    for family in ('arial', 'arialbd', 'calibri', 'segoeui', 'consola', 'times', 'DejaVuSans', 'LiberationSans-Regular'):
        for size in (18, 24, 32, 46):
            try:
                font = ImageFont.truetype(family + '.ttf', size)
            except OSError:
                continue
            for char in string.ascii_letters + string.digits + '/+%&()':
                tile = Image.new('L', (80, 80))
                ImageDraw.Draw(tile).text((4, 4), char, font=font, fill=255)
                mask = (np.asarray(tile) > 127).astype('uint8') * 255
                x, y, w, h = cv2.boundingRect(mask)
                if w and h:
                    vec, ratio = _feature(mask[y:y+h, x:x+w])
                    labels.append(char)
                    vectors.append(vec)
                    ratios.append(ratio)
    if not labels:
        raise ValueError("Install Arial or DejaVu Sans for local character matching.")
    return labels, np.stack(vectors), np.array(ratios, dtype='float32')


def _runs(bits):
    changes = np.diff(np.r_[0, bits, 0])
    return zip(np.flatnonzero(changes == 1), np.flatnonzero(changes == -1))


def _line(row):
    height = len(row)
    boxes = []
    for left, right in _runs(row.any(axis=0)):
        _, top, width, h = cv2.boundingRect(row[:, left:right])
        boxes.append((left, top, width, h))
    if not 2 <= len(boxes) <= 220:
        return ''
    labels, templates, ratios = _templates()
    result = []
    end = 0
    for x, y, w, h in boxes:
        gap = x - end
        end = x + w
        if result and gap >= height * .36:
            result.append(' ')
        patch = row[y:y+h, x:x+w]
        if h < height * .35:
            char = '-' if w > h * 1.6 else ',' if h > w * 1.45 else '.'
        elif w < height * .28 and not patch.any(axis=1).all() and patch.any(axis=1).mean() < .58:
            char = ':'
        else:
            feature, ratio = _feature(patch)
            scores = np.einsum('ij,j->i', templates, feature) - .16 * abs(ratios - ratio)
            index = np.argmax(scores)
            char = labels[index] if scores[index] >= .77 else '?'
        result.append(char)
    return ''.join(result)


def _key(text):
    return re.sub('[^A-Z0-9]', '', text.upper()).translate(str.maketrans('01L', 'OII'))


_ALIASES = {
    'donor_name': ['name', 'patient name', 'patient', 'donor name'],
    'referring_hospital': ['hospital', 'referring hospital'],
    'date_of_birth': ['DOB', 'birth date', 'date of birth'],
    'admission_diagnosis': ['diagnosis', 'admission diagnosis'],
    'admission_date': ['date of admission', 'admission date'],
    'referral_date': ['date of referral', 'referral date'],
    'admission_time': ['time of admission', 'admission time'],
    'referral_time': ['time of referral', 'referral time'],
    'hgb_1': ['Hb', 'hemoglobin'], 'crea_1': ['creatinine'],
    'plt_1': ['platelet', 'platelets'], 'hct_1': ['hematocrit'],
    'na_1': ['sodium'], 'k_1': ['potassium'],
}


def _map(lines, fields):
    lookup = {}
    for field in fields:
        if field.get('type') != 'text':
            continue
        fid = field['id']
        names = [fid, field['label'], *_ALIASES.get(fid, [])]
        if fid.endswith('_1'):
            names.append(fid[:-2])
        for name in names:
            key = _key(name)
            if key:
                lookup.setdefault(key, set()).add(fid)
    values = {}
    for line in lines:
        match = re.fullmatch(r'([^:]+?)\s*:\s*(.+)', line)
        if not match:
            match = re.fullmatch(r'(.+?)\s+([0-9].*)', line)
        if not match or '?' in line:
            continue
        label, value = match.groups()
        candidates = lookup.get(_key(label), set())
        if len(candidates) != 1:
            continue
        fid = next(iter(candidates))
        if fid == 'age' or fid.endswith('_1') or 'date' in fid or 'time' in fid:
            value = value.translate(str.maketrans('OolI', '0011'))
            if not re.fullmatch(r'[0-9.:/-]+', value):
                continue
        elif ':' in value:
            continue
        values.setdefault(fid, set()).add(value.strip())
    return {fid: next(iter(v)) for fid, v in values.items() if len(v) == 1}


def recognize(image, fields):
    """Return unverified suggestions for coordinator review."""
    gray = np.asarray(image.convert('L'))
    if max(gray.shape) > 3000:
        scale = 3000 / max(gray.shape)
        gray = cv2.resize(gray, None, fx=scale, fy=scale, interpolation=cv2.INTER_AREA)
    mask = cv2.adaptiveThreshold(gray, 255, cv2.ADAPTIVE_THRESH_GAUSSIAN_C,
                                 cv2.THRESH_BINARY_INV, 51, 18)
    for kernel in ((max(60, mask.shape[1] // 6), 1), (1, max(60, len(mask) // 6))):
        rules = cv2.morphologyEx(mask, cv2.MORPH_OPEN, np.ones(kernel, np.uint8))
        mask[rules > 0] = 0
    lines = []
    for start, stop in _runs(mask.any(axis=1)):
        if 8 <= stop - start <= 180:
            line = _line(mask[start:stop])
            if line:
                lines.append(line)
        if len(lines) >= 120:
            break
    return {'text': '\n'.join(lines), 'values': _map(lines, fields)}

