"""Prints a folder's pictures, made small, into the log as base64: pictures.py <folder>"""
import base64, glob, io, os, sys
from PIL import Image
for f in sorted(glob.glob(os.path.join(sys.argv[1], "*.[jp][pn]g"))):
    try:
        im = Image.open(f).convert("RGB")
    except Exception as e:
        print("PROBLEM:", f, e); continue
    size = im.size
    im.thumbnail((900, 900))
    b = io.BytesIO(); im.save(b, "JPEG", quality=70)
    print("PICTURE", os.path.splitext(os.path.basename(f))[0], *size, base64.b64encode(b.getvalue()).decode())
