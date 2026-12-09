"""Scale the CF6-6 HP compressor section (NASA CR-159786, Fig. 4-27) to inches.

The LM2500 and the CF6-6 share this compressor. The figure is a mirrored
section without a scale. Each of the 16 rotor rows is found as a solid black
run in a band just inside the tip line. The vertical scale and centreline are
fitted by least squares to the nominal rotor tip radii in Table A-IIa of the
same report. Stator hub and tip radii are read where each white vane box ends.

usage: python -I digitize_hpc.py 19800018863.pdf
Source PDF: https://ntrs.nasa.gov/api/citations/19800018863/downloads/19800018863.pdf
Requires PyMuPDF, Pillow and numpy. Prints a JSON table in inches.
"""
import io
import json
import sys

import fitz
import numpy as np
from PIL import Image

PAGE = 94  # zero-based PDF page with Figure 4-27 (printed page 81)
# Table A-IIa nominal rotor blade tip radii, inches, stages 1-16.
TIP = [14.373, 14.143, 13.925, 13.733, 13.553, 13.396, 13.251, 13.222,
       13.223, 13.226, 13.220, 13.224, 13.224, 13.212, 13.151, 13.066]


def runs(mask, lo, hi, threshold=0.9, min_width=10):
    out, start = [], None
    for x in range(lo, hi):
        if mask[x] > threshold and start is None:
            start = x
        elif mask[x] <= threshold and start is not None:
            if x - start >= min_width:
                out.append((start, x))
            start = None
    return out


def main(pdf):
    pix = fitz.open(pdf)[PAGE].get_pixmap(dpi=300)
    dark = np.array(Image.open(io.BytesIO(pix.tobytes("png"))).convert("L")) < 110
    rotors = [(a + b) // 2 for a, b in runs(dark[1030:1046].mean(0), 450, 2050)]
    if len(rotors) != 16:
        raise SystemExit(f"expected 16 rotor rows, found {len(rotors)}")
    tops = []
    for x in rotors:
        ys = []
        for dx in (-4, 0, 4):
            y = 1040
            while dark[y - 1, x + dx]:
                y -= 1
            ys.append(y)
        tops.append(float(np.median(ys)))
    tip = np.array(TIP)
    (yc, k), *_ = np.linalg.lstsq(np.c_[np.ones(16), -tip], np.array(tops), rcond=None)
    radius = lambda y: (yc - y) / k
    station = lambda x: (x - rotors[0]) / k
    stators = []
    for i in range(15):
        hi, lo = [], []
        for x in np.linspace(rotors[i], rotors[i + 1], 9)[2:7].astype(int):
            col = dark[:, x]
            if col[1045]:
                continue
            yb = yt = 1045
            while not col[yb + 1]:
                yb += 1
            while not col[yt - 1]:
                yt -= 1
            hi.append(yt)
            lo.append(yb)
        mid = (rotors[i] + rotors[i + 1]) / 2
        stators.append(dict(stage=i + 1, station_in=round(station(mid), 2),
                            tip_in=round(radius(np.median(hi)), 2),
                            hub_in=round(radius(np.median(lo)), 2)))
    print(json.dumps(dict(
        px_per_in=round(k, 3), centreline_px=round(yc, 1),
        tip_residual_px=[round(t - (yc - k * r), 1) for t, r in zip(tops, TIP)],
        rotor_station_in=[round(station(x), 2) for x in rotors],
        stators=stators), indent=1))


if __name__ == "__main__":
    main(sys.argv[1])
