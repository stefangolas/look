"""LM2500 station table, full-scale millimetres.

Station s runs downstream from the compressor front frame forward flange.
Radii are from the engine axis. Each block names its basis; LM2500.md,
"Dimension provenance", gives the citations.
"""
from math import cos, radians, tau

IN = 25.4

# ---------------------------------------------------------------- HPC
# Basis: the CF6-6/LM2500 compressor section (NASA CR-159786, Fig. 4-27)
# scaled to the Table A-IIa nominal rotor tip radii; see
# lm2500_refs/digitize_hpc.py and hpc_digitized.json.
R1_STATION = 680.0                    # chosen: places the HPC behind the CFF
ROTOR_STATION_IN = [0.0, 4.26, 8.66, 12.03, 15.39, 18.07, 20.69, 23.14,
                    26.41, 28.67, 30.70, 32.60, 34.33, 36.15, 38.02, 39.75]
ROTOR_TIP_IN = [14.373, 14.143, 13.925, 13.733, 13.553, 13.396, 13.251, 13.222,
                13.223, 13.226, 13.220, 13.224, 13.224, 13.212, 13.151, 13.066]
# Rotor axial chord at mid-span, figure-derived; stage 8 is interpolated
# because a drawing line crosses its mid-span row.
ROTOR_AXIAL_IN = [1.40, 1.67, 1.16, 1.07, 0.83, 0.89, 0.89, 0.85,
                  0.77, 0.77, 0.63, 0.63, 0.83, 0.80, 0.77, 0.71]
# Stator rows S1..S15, figure-derived: (station, hub, tip) inches from rotor 1.
STATOR_IN = [
    (2.03, 7.89, 14.15), (6.46, 8.49, 13.88), (10.35, 9.23, 13.76),
    (13.71, 9.77, 13.55), (16.73, 10.19, 13.40), (19.38, 10.45, 13.25),
    (21.92, 10.72, 13.16), (24.78, 11.02, 13.04), (27.54, 11.26, 13.19),
    (29.69, 11.50, 13.19), (31.65, 11.67, 13.19), (33.47, 11.85, 13.19),
    (35.24, 11.95, 13.19), (37.09, 12.06, 13.19), (38.89, 12.09, 13.07)]
# Axial space between consecutive rotor rows, figure-derived (inches).
ROTOR_GAP_IN = [2.59, 2.80, 2.32, 2.29, 1.82, 1.67, 1.94, 2.80, 1.40, 1.25,
                1.22, 0.95, 0.95, 1.01, 0.92]
IGV_IN = (-2.30, 7.25, 14.45)          # figure-derived station, hub, tip
OGV_IN = (41.4, 12.10, 13.07)          # station chosen; annulus = S15 exit

ROTOR_S = [R1_STATION + x * IN for x in ROTOR_STATION_IN]
STATOR_S = [R1_STATION + s * IN for s, _, _ in STATOR_IN]
IGV_STATION = R1_STATION + IGV_IN[0] * IN
OGV_STATION = R1_STATION + OGV_IN[0] * IN


def _rotor_hub_in(i):
    """Hub radius at rotor i (0-based): mean of the neighbouring vane hubs."""
    before = IGV_IN[1] if i == 0 else STATOR_IN[i - 1][1]
    after = STATOR_IN[i][1] if i < 15 else OGV_IN[1]
    return (before + after) / 2


ROTOR_HUB = [_rotor_hub_in(i) * IN for i in range(16)]
ROTOR_TIP = [t * IN for t in ROTOR_TIP_IN]
STATOR_HUB = [h * IN for _, h, _ in STATOR_IN]
STATOR_TIP = [t * IN for _, _, t in STATOR_IN]

# Blade and vane counts are not published. Illustrative counts follow a
# mid-span solidity of 1.25 (rotors) and 1.35 (stators) for the measured chords.
ROTOR_STAGGER = 45.0  # mid-span, illustrative


def _count(r_mid, axial, solidity):
    chord = axial / cos(radians(ROTOR_STAGGER))
    return int(round(tau * r_mid * solidity / chord))


ROTOR_COUNT = [_count((h + t) / 2, a * IN, 1.25)
               for h, t, a in zip(ROTOR_HUB, ROTOR_TIP, ROTOR_AXIAL_IN)]
STATOR_AXIAL = [0.62 * g * IN for g in ROTOR_GAP_IN]
STATOR_COUNT = [_count((h + t) / 2, a, 1.35)
                for h, t, a in zip(STATOR_HUB, STATOR_TIP, STATOR_AXIAL)]
IGV_COUNT = 36    # illustrative
OGV_COUNT = 2 * STATOR_COUNT[-1]  # illustrative

VARIABLE_ROWS = 7  # IGV + S1..S6 [N, Fig 2-25]

# ---------------------------------------------------------------- frames
CFF_FRONT, CFF_AFT = 0.0, 560.0            # illustrative
BELLMOUTH_LIP = -700.0                      # illustrative
CRF_FRONT, CRF_AFT = 1735.0, 2440.0         # illustrative

# ---------------------------------------------------------------- combustor
# CF6-50 proxy (NASA CR-134737, Table IV): dome height 114.3 mm, burning
# length 348 mm, 30 nozzles at 69.1 mm spacing (mean dome radius 330 mm,
# derived: 30 x 69.1 / 2 pi).
DOME_STATION = 2140.0
DOME_INNER, DOME_OUTER = 330.0 - 57.15, 330.0 + 57.15
COMBUSTOR_EXIT = DOME_STATION + 348.0
NOZZLES = 30

# ---------------------------------------------------------------- HPT
# Tip radii: CF6-6D grind dimensions (NASA CR-159786, Tables A-XXIII, A-XXVI).
# Hub radii, stations and chords are illustrative.
HPT = dict(
    n1=dict(s=2520.0, hub=362.0, tip=419.0, segments=32, per=2, axial=52.0),
    r1=dict(s=2585.0, hub=360.0, tip=16.587 * IN, count=88, axial=42.0),
    n2=dict(s=2650.0, hub=356.0, tip=432.0, segments=33, per=2, axial=50.0),
    r2=dict(s=2715.0, hub=352.0, tip=17.237 * IN, count=90, axial=44.0),
)

# ---------------------------------------------------------------- TMF + PT
# Illustrative flow path. Vane segment sizes are sourced: PT stage 1 nozzle
# 14 segments x 6 vanes in the TMF; stages 2-6 six vanes per segment.
TMF_FRONT, TMF_AFT = 2760.0, 3075.0
PT_STAGES = []
for k in range(6):
    r_s = 3120.0 + 150.0 * k
    hub = 455.0 + 4.0 * k
    tip = 640.0 + 32.0 * k
    PT_STAGES.append(dict(
        stage=k + 1,
        nozzle=dict(s=r_s - 72.0, hub=hub - 2, tip=tip - 12,
                    segments=14 if k == 0 else (16, 18, 18, 20, 20)[k - 1],
                    per=6, axial=58.0 + 4 * k),
        rotor=dict(s=r_s, hub=hub, tip=tip, count=(112, 116, 120, 124, 128, 132)[k],
                   axial=50.0 + 4 * k)))
TRF_FRONT, TRF_AFT = 3980.0, 4420.0
COUPLING_FLANGE = 5820.0   # closing dimension: bellmouth lip to here is 6520 mm
