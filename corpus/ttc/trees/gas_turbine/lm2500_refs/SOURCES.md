# LM2500 numeric source extracts

This file records the numbers the model uses from public documents, each with
its table or page. It also says how each number was checked. The PDFs are not
kept in the repository; their URLs are below.

## A. NASA CR-159786, *CF6-6D Engine Performance Deterioration* (GE, 1980)

URL: https://ntrs.nasa.gov/api/citations/19800018863/downloads/19800018863.pdf

The LM2500 gas generator shares the CF6-6 high-pressure compressor. Its
aerodynamic design paper is titled "Aerodynamic development and performance
of the CF6-6/LM2500 compressor" (Klapproth, Miller and Parker, AIAA/ISABE
1979-7030; paywalled, not read). The HP turbine is the CF6-6 design. The
values below are therefore a **CF6-6 proxy** for the LM2500.

### A1. HPC rotor blade tip radii, nominal, inches

Source: Table A-IIa, printed p. 142, ESN 451-144. The same nominal column
appears in Tables A-IIb to A-IIk.

Checked against the PDF text layer: every value is identical.

| Stage | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Tip radius (in) | 14.373 | 14.143 | 13.925 | 13.733 | 13.553 | 13.396 | 13.251 | 13.222 |

| Stage | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Tip radius (in) | 13.223 | 13.226 | 13.220 | 13.224 | 13.224 | 13.212 | 13.151 | 13.066 |

### A2. HPC stator case flange rabbet diameters

Source: Table A-VII, printed p. 163. The text layer gives limits near
32.720 in and 26.716-26.816 in.

- Forward case, forward rabbet: 32.72 in.
- Forward case, aft rabbet: 26.75 in.
- Aft case, forward rabbet: 26.745 in.
- Aft case, aft rabbet: 26.453 in.

The rear-case values come from the delegated read; only the forward-case
column was checked here.

Fig. A-6 (printed p. 162) shows the forward/aft case split. On Fig. 4-27 the
split flange sits over about rotor 13. [N] instead places the LM2500 split
between stator 11 and rotor 12 (front casing IGV-S11). The model follows [N].

### A3. HPT blade tip radii, grind dimension, inches

Checked on the page images: the text layer is garbled at these pages.

- Stage 1: "Original Grind" 16.587 in; some engines show 16.552 in. Source: Table A-XXIII, printed p. 190.
- Stage 2: grind dimension 17.237 ± .002 in. Source: Table A-XXVI, printed p. 193.

### A4. HPC section geometry, figure-derived

Fig. 4-27 (printed p. 81) is a mirrored HPC section with no scale.
`digitize_hpc.py` scales it as follows:

- It fits the vertical scale and centreline by least squares to the A1 tip
  radii, locating each of the 16 rotor rows automatically.
- The fit is 33.584 px/in. Tip residuals are within ±4.1 px (±0.12 in).
- It then reads the stator hub and tip radii, the rotor axial stations and
  the mid-span axial chords.

Output: `hpc_digitized.json`.

Treat these values as **figure-derived** (±0.15 in).

## B. NASA CR-134737 (CF6-50 combustor)

URL: https://ntrs.nasa.gov/api/citations/19750018940/downloads/19750018940.pdf

Source: Table IV, p. 20, as reported by the delegated read. The text layer
scrambles the table. The values were aligned using the ratios printed in the
same table, which check: 34.8 / 11.43 = 3.04 and 6.91 / 11.43 = 0.60.

| Quantity | Value |
| --- | --- |
| Overall system length | 75.95 cm |
| Burning length | 34.8 cm |
| Dome height | 11.43 cm |
| Fuel nozzle count | 30 |
| Nozzle spacing | 6.91 cm |

Derived: 30 × 6.91 cm / 2π gives a mean dome radius of 33.0 cm.

Treat these as a **CF6-50 proxy**: the LM2500 also has 30 nozzles.

## C. US Navy procurement notices (LM2500 HP turbine kits)

1. N6449825PD420093 (January 2025), SST HPT kit:
   - 88 stage 1 blades;
   - 32 stage 1 nozzle guide vane segments, one of them a borescope part;
   - 90 stage 2 blades;
   - 33 stage 2 nozzle segments, one of them a borescope part.

   URL: https://www.highergov.com/contract-opportunity/lm2500-non-oem-high-pressure-turbine-material-proc-n6449825pd420093-r-5fb7e/

   The notice does not state that one kit equals one engine set. The model
   assumes it does.
2. N00024-18-R-4115 (paired-blade variant). Four full sets total 216 stage 1
   and 232 stage 2 blade parts, and 128 stage 1 and 132 stage 2 nozzles.
   Per set that is 54 and 58 paired parts, and 32 and 33 nozzle segments.

   URL: https://www.highergov.com/contract-opportunity/ge-lm2500-single-shank-turbine-sst-gas-turbine-h-n00024-18-r-4115-p-e59d6/

The C notices were read by the delegated search; the HigherGov pages were not
re-fetched here.

## D. LM2500 descriptive sources

See the source table in `../LM2500.md`: NAVEDTRA 14114, the GE datasheet,
Forecast International, and the SWOS/FAS lessons. They supply counts and
arrangement, not dimensions.
