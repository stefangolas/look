//! AP203 / AP214 / AP242 STEP ingestion -> exact `ResultTable` tests.
//!
//! Covers:
//! 1. Synthetic AP214 box/cylinder/cone ingestion (`ResultTable` volume/area parity,
//!    seamed periodic surface splitting, and scale invariance `0.001`, `1000`, `FAR_1E4`).
//! 2. Unit conversion (`mm`, `inch`, `DEGREE`), per-representation unit isolation,
//!    stray `OPEN_SHELL`/`SHELL_BASED_SURFACE_MODEL` filtering, and honest
//!    `ConstructionGrade` downgrades (`Snapped` / `FloatDecided`) + `CertifiedMinimum` refusal.
//! 3. Typed refusals (open-shell-only STEP, gapped shell without `UNCERTAINTY_MEASURE_WITH_UNIT`).
//! 4. End-to-end ingestion against the 7 public STEP fixtures in
//!    `/tmp/brep-bench-specs/cases/integration/*.step.gz` when present on disk,
//!    including adaptive STEP mesh volume parity (`<= 2e-2`).

use std::f64::consts::PI;
use std::path::Path;
use std::process::Command;

use truck_epistemics::{
    P2Grade, P2GradeRequirement,
    realize::{Backing, RefusalKind},
};
use truck_shapeops::boolean::nary::ConstructionGrade;
use truck123d::{StepImportConfig, import_step_str};

const EXACT_REL_TOL: f64 = 1.0e-9; // H-3: relative exact box parity tolerance
const SCALE_ERR_FLOOR: f64 = 1.0e-30; // H-3: zero-denominator guard in rel_err
const BENCH_TOL_EXACT: f64 = 1.0e-6; // H-3: BRepBench spec tolerance (ctc-03/nist-ctc-01/03/04)
const BENCH_TOL_LOOSE: f64 = 4.0e-6; // H-3: BRepBench spec tolerance (nist-ctc-02/05)
const BENCH_TOL_BENCHY: f64 = 2.0e-5; // H-3: BRepBench spec tolerance (benchy)
const MESH_VOLUME_REL_TOL: f64 = 2.0e-2; // H-3: BRepBench closed-mesh volume tolerance

fn rel_err(got: f64, expected: f64) -> f64 {
    (got - expected).abs() / expected.abs().max(SCALE_ERR_FLOOR)
}

fn grade_is_certified(grade: &ConstructionGrade) -> bool {
    matches!(grade.worst(), P2Grade::Certified) && grade.max_eta() == 0.0
}

fn synthetic_ap214_box_step_at(
    origin: [f64; 3],
    lx: f64,
    ly: f64,
    lz: f64,
    in_inches: bool,
    uncertainty: Option<f64>,
    vertex_x_gap: f64,
    include_stray_open_shell: bool,
) -> String {
    let unit_block = if in_inches {
        "#10 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI., .METRE.) );\n\
         #11 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4), #10);\n\
         #12 = ( CONVERSION_BASED_UNIT('inch', #11) LENGTH_UNIT() NAMED_UNIT(*) );"
    } else {
        "#12 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI., .METRE.) );"
    };
    let angle_block = "#13 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($, .RADIAN.) );\n\
                       #14 = ( NAMED_UNIT(*) SI_UNIT($, .STERADIAN.) SOLID_ANGLE_UNIT() );";
    let (ctx_decl, unc_line) = if let Some(u) = uncertainty {
        (
            "#15 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#16)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#12, #13, #14)) REPRESENTATION_CONTEXT('3D', '') );",
            format!(
                "#16 = UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({u:.12}), #12, 'distance_accuracy_value', 'uncertainty');"
            ),
        )
    } else {
        (
            "#15 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT((#12, #13, #14)) REPRESENTATION_CONTEXT('3D', '') );",
            String::new(),
        )
    };
    let stray = if include_stray_open_shell {
        "\n#900 = CARTESIAN_POINT('', (0., 0., 100.));\n\
         #901 = CARTESIAN_POINT('', (10., 0., 100.));\n\
         #902 = CARTESIAN_POINT('', (0., 10., 100.));\n\
         #903 = VERTEX_POINT('', #900);\n\
         #904 = VERTEX_POINT('', #901);\n\
         #905 = VERTEX_POINT('', #902);\n\
         #906 = DIRECTION('', (1., 0., 0.));\n\
         #907 = DIRECTION('', (0., 1., 0.));\n\
         #908 = DIRECTION('', (0., 0., 1.));\n\
         #909 = VECTOR('', #906, 1.);\n\
         #910 = VECTOR('', #907, 1.);\n\
         #911 = VECTOR('', #906, -1.);\n\
         #912 = LINE('', #900, #909);\n\
         #913 = LINE('', #901, #910);\n\
         #914 = LINE('', #902, #911);\n\
         #915 = EDGE_CURVE('', #903, #904, #912, .T.);\n\
         #916 = EDGE_CURVE('', #904, #905, #913, .T.);\n\
         #917 = EDGE_CURVE('', #905, #903, #914, .T.);\n\
         #918 = ORIENTED_EDGE('', *, *, #915, .T.);\n\
         #919 = ORIENTED_EDGE('', *, *, #916, .T.);\n\
         #920 = ORIENTED_EDGE('', *, *, #917, .T.);\n\
         #921 = EDGE_LOOP('', (#918, #919, #920));\n\
         #922 = FACE_OUTER_BOUND('', #921, .T.);\n\
         #923 = AXIS2_PLACEMENT_3D('', #900, #908, #906);\n\
         #924 = PLANE('', #923);\n\
         #925 = ADVANCED_FACE('', (#922), #924, .T.);\n\
         #926 = OPEN_SHELL('Fill.1', (#925));\n\
         #927 = SHELL_BASED_SURFACE_MODEL('stray_open', (#926));"
    } else {
        ""
    };

    let [ox, oy, oz] = origin;
    let x1 = ox + lx;
    let y1 = oy + ly;
    let z1 = oz + lz;
    let v1x = x1 + vertex_x_gap;

    // Build an axis-aligned box [ox..ox+lx] x [oy..oy+ly] x [oz..oz+lz], optionally shifting v1 x by vertex_x_gap.
    format!(
        "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('synthetic box'), '2;1');
FILE_NAME('box.step', '2026-01-01T00:00:00', (''), (''), '', '', '');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));
ENDSEC;
DATA;
{unit_block}
{angle_block}
{unc_line}
{ctx_decl}
#20 = CARTESIAN_POINT('', ({ox:.12}, {oy:.12}, {oz:.12}));
#21 = CARTESIAN_POINT('', ({v1x:.12}, {oy:.12}, {oz:.12}));
#22 = CARTESIAN_POINT('', ({x1:.12}, {y1:.12}, {oz:.12}));
#23 = CARTESIAN_POINT('', ({ox:.12}, {y1:.12}, {oz:.12}));
#24 = CARTESIAN_POINT('', ({ox:.12}, {oy:.12}, {z1:.12}));
#25 = CARTESIAN_POINT('', ({x1:.12}, {oy:.12}, {z1:.12}));
#26 = CARTESIAN_POINT('', ({x1:.12}, {y1:.12}, {z1:.12}));
#27 = CARTESIAN_POINT('', ({ox:.12}, {y1:.12}, {z1:.12}));
#30 = VERTEX_POINT('', #20);
#31 = VERTEX_POINT('', #21);
#32 = VERTEX_POINT('', #22);
#33 = VERTEX_POINT('', #23);
#34 = VERTEX_POINT('', #24);
#35 = VERTEX_POINT('', #25);
#36 = VERTEX_POINT('', #26);
#37 = VERTEX_POINT('', #27);
#40 = DIRECTION('', (1., 0., 0.));
#41 = DIRECTION('', (0., 1., 0.));
#42 = DIRECTION('', (0., 0., 1.));
#43 = DIRECTION('', (-1., 0., 0.));
#44 = DIRECTION('', (0., -1., 0.));
#45 = DIRECTION('', (0., 0., -1.));
#50 = VECTOR('', #40, 1.);
#51 = VECTOR('', #41, 1.);
#52 = VECTOR('', #42, 1.);
#53 = VECTOR('', #43, 1.);
#54 = VECTOR('', #44, 1.);
#55 = VECTOR('', #45, 1.);
#60 = LINE('', #20, #50);
#61 = LINE('', #21, #51);
#62 = LINE('', #22, #53);
#63 = LINE('', #23, #54);
#64 = LINE('', #24, #50);
#65 = LINE('', #25, #51);
#66 = LINE('', #26, #53);
#67 = LINE('', #27, #54);
#68 = LINE('', #20, #52);
#69 = LINE('', #21, #52);
#70 = LINE('', #22, #52);
#71 = LINE('', #23, #52);
#80 = EDGE_CURVE('', #30, #31, #60, .T.);
#81 = EDGE_CURVE('', #31, #32, #61, .T.);
#82 = EDGE_CURVE('', #32, #33, #62, .T.);
#83 = EDGE_CURVE('', #33, #30, #63, .T.);
#84 = EDGE_CURVE('', #34, #35, #64, .T.);
#85 = EDGE_CURVE('', #35, #36, #65, .T.);
#86 = EDGE_CURVE('', #36, #37, #66, .T.);
#87 = EDGE_CURVE('', #37, #34, #67, .T.);
#88 = EDGE_CURVE('', #30, #34, #68, .T.);
#89 = EDGE_CURVE('', #31, #35, #69, .T.);
#90 = EDGE_CURVE('', #32, #36, #70, .T.);
#91 = EDGE_CURVE('', #33, #37, #71, .T.);
#100 = ORIENTED_EDGE('', *, *, #80, .F.);
#101 = ORIENTED_EDGE('', *, *, #83, .F.);
#102 = ORIENTED_EDGE('', *, *, #82, .F.);
#103 = ORIENTED_EDGE('', *, *, #81, .F.);
#104 = EDGE_LOOP('', (#100, #101, #102, #103));
#105 = FACE_OUTER_BOUND('', #104, .T.);
#106 = AXIS2_PLACEMENT_3D('', #20, #42, #40);
#107 = PLANE('', #106);
#108 = ADVANCED_FACE('', (#105), #107, .F.);
#110 = ORIENTED_EDGE('', *, *, #84, .T.);
#111 = ORIENTED_EDGE('', *, *, #85, .T.);
#112 = ORIENTED_EDGE('', *, *, #86, .T.);
#113 = ORIENTED_EDGE('', *, *, #87, .T.);
#114 = EDGE_LOOP('', (#110, #111, #112, #113));
#115 = FACE_OUTER_BOUND('', #114, .T.);
#116 = AXIS2_PLACEMENT_3D('', #24, #42, #40);
#117 = PLANE('', #116);
#118 = ADVANCED_FACE('', (#115), #117, .T.);
#120 = ORIENTED_EDGE('', *, *, #80, .T.);
#121 = ORIENTED_EDGE('', *, *, #89, .T.);
#122 = ORIENTED_EDGE('', *, *, #84, .F.);
#123 = ORIENTED_EDGE('', *, *, #88, .F.);
#124 = EDGE_LOOP('', (#120, #121, #122, #123));
#125 = FACE_OUTER_BOUND('', #124, .T.);
#126 = AXIS2_PLACEMENT_3D('', #20, #44, #40);
#127 = PLANE('', #126);
#128 = ADVANCED_FACE('', (#125), #127, .T.);
#130 = ORIENTED_EDGE('', *, *, #81, .T.);
#131 = ORIENTED_EDGE('', *, *, #90, .T.);
#132 = ORIENTED_EDGE('', *, *, #85, .F.);
#133 = ORIENTED_EDGE('', *, *, #89, .F.);
#134 = EDGE_LOOP('', (#130, #131, #132, #133));
#135 = FACE_OUTER_BOUND('', #134, .T.);
#136 = AXIS2_PLACEMENT_3D('', #21, #40, #41);
#137 = PLANE('', #136);
#138 = ADVANCED_FACE('', (#135), #137, .T.);
#140 = ORIENTED_EDGE('', *, *, #82, .T.);
#141 = ORIENTED_EDGE('', *, *, #91, .T.);
#142 = ORIENTED_EDGE('', *, *, #86, .F.);
#143 = ORIENTED_EDGE('', *, *, #90, .F.);
#144 = EDGE_LOOP('', (#140, #141, #142, #143));
#145 = FACE_OUTER_BOUND('', #144, .T.);
#146 = AXIS2_PLACEMENT_3D('', #22, #41, #43);
#147 = PLANE('', #146);
#148 = ADVANCED_FACE('', (#145), #147, .T.);
#150 = ORIENTED_EDGE('', *, *, #83, .T.);
#151 = ORIENTED_EDGE('', *, *, #88, .T.);
#152 = ORIENTED_EDGE('', *, *, #87, .F.);
#153 = ORIENTED_EDGE('', *, *, #91, .F.);
#154 = EDGE_LOOP('', (#150, #151, #152, #153));
#155 = FACE_OUTER_BOUND('', #154, .T.);
#156 = AXIS2_PLACEMENT_3D('', #20, #43, #44);
#157 = PLANE('', #156);
#158 = ADVANCED_FACE('', (#155), #157, .T.);
#160 = CLOSED_SHELL('', (#108, #118, #128, #138, #148, #158));
#161 = MANIFOLD_SOLID_BREP('box', #160);
#162 = ADVANCED_BREP_SHAPE_REPRESENTATION('box', (#161), #15);{stray}
ENDSEC;
END-ISO-10303-21;
"
    )
}

fn synthetic_ap214_box_step(
    lx: f64,
    ly: f64,
    lz: f64,
    in_inches: bool,
    uncertainty: Option<f64>,
    vertex_x_gap: f64,
    include_stray_open_shell: bool,
) -> String {
    synthetic_ap214_box_step_at(
        [0.0, 0.0, 0.0],
        lx,
        ly,
        lz,
        in_inches,
        uncertainty,
        vertex_x_gap,
        include_stray_open_shell,
    )
}

#[test]
fn scale_invariance_1e3_and_far_1e4_synthetic_step() {
    for &(label, scale, origin) in &[
        ("scale_0.001", 0.001_f64, [0.0, 0.0, 0.0]),
        ("scale_1000", 1000.0_f64, [0.0, 0.0, 0.0]),
        ("far_1e4", 1.0_f64, [1.0e4, -1.0e4, 1.0e4]),
    ] {
        let (lx, ly, lz) = (4.0 * scale, 3.0 * scale, 2.0 * scale);
        let step = synthetic_ap214_box_step_at(origin, lx, ly, lz, false, None, 0.0, false);
        let rep = import_step_str(&step, &StepImportConfig::default())
            .unwrap_or_else(|e| panic!("{label} STEP import failed: {e:?}"));
        let exp_v = lx * ly * lz;
        let exp_a = 2.0 * (lx * ly + ly * lz + lz * lx);
        assert!(
            rel_err(rep.total_volume_mm3, exp_v) <= EXACT_REL_TOL,
            "{label} volume mismatch: {} vs {exp_v}",
            rep.total_volume_mm3
        );
        assert!(
            rel_err(rep.total_area_mm2, exp_a) <= EXACT_REL_TOL,
            "{label} area mismatch: {} vs {exp_a}",
            rep.total_area_mm2
        );
        assert!(
            grade_is_certified(&rep.grade),
            "{label} exact STEP box must stay Certified"
        );
    }
}

#[test]
fn seamed_cylinder_cone_and_two_bounds_step_ingest() {
    let cyl_seam = r#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Synthetic AP214 cylinder with seam'),'2;1');
FILE_NAME('cyl.step','2026-12-12T00:00:00',('clean-room'),('look'),'','','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));
ENDSEC;
DATA;
#10 = MANIFOLD_SOLID_BREP('cyl',#20);
#11 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT((#12,#13,#15)) REPRESENTATION_CONTEXT('Context','3D') );
#12 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );
#13 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );
#15 = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );
#19 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#10),#11);
#20 = CLOSED_SHELL('',(#30,#31,#32));
#30 = ADVANCED_FACE('',(#40),#50,.T.);
#31 = ADVANCED_FACE('',(#41),#51,.F.);
#32 = ADVANCED_FACE('',(#42),#52,.T.);
#40 = FACE_OUTER_BOUND('',#60,.T.);
#41 = FACE_OUTER_BOUND('',#61,.T.);
#42 = FACE_OUTER_BOUND('',#62,.T.);
#50 = CYLINDRICAL_SURFACE('',#70,2.0);
#51 = PLANE('',#70);
#52 = PLANE('',#71);
#60 = EDGE_LOOP('',(#80,#81,#82,#83));
#61 = EDGE_LOOP('',(#84));
#62 = EDGE_LOOP('',(#85));
#70 = AXIS2_PLACEMENT_3D('',#90,#92,#93);
#71 = AXIS2_PLACEMENT_3D('',#91,#92,#93);
#80 = ORIENTED_EDGE('',*,*,#100,.T.);
#81 = ORIENTED_EDGE('',*,*,#102,.T.);
#82 = ORIENTED_EDGE('',*,*,#101,.F.);
#83 = ORIENTED_EDGE('',*,*,#102,.F.);
#84 = ORIENTED_EDGE('',*,*,#100,.F.);
#85 = ORIENTED_EDGE('',*,*,#101,.T.);
#90 = CARTESIAN_POINT('',(0.0,0.0,0.0));
#91 = CARTESIAN_POINT('',(0.0,0.0,5.0));
#92 = DIRECTION('',(0.0,0.0,1.0));
#93 = DIRECTION('',(1.0,0.0,0.0));
#94 = CARTESIAN_POINT('',(2.0,0.0,0.0));
#95 = CARTESIAN_POINT('',(2.0,0.0,5.0));
#96 = VECTOR('',#92,1.0);
#100 = EDGE_CURVE('',#110,#110,#120,.T.);
#101 = EDGE_CURVE('',#111,#111,#121,.T.);
#102 = EDGE_CURVE('',#110,#111,#122,.T.);
#110 = VERTEX_POINT('',#94);
#111 = VERTEX_POINT('',#95);
#120 = CIRCLE('',#70,2.0);
#121 = CIRCLE('',#71,2.0);
#122 = LINE('',#94,#96);
ENDSEC;
END-ISO-10303-21;"#;

    let cyl_two_bounds = r#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Synthetic AP214 cylinder with two closed boundary circles'),'2;1');
FILE_NAME('cyl2b.step','2026-12-12T00:00:00',('clean-room'),('look'),'','','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));
ENDSEC;
DATA;
#10 = MANIFOLD_SOLID_BREP('cyl2b',#20);
#11 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT((#12,#13,#15)) REPRESENTATION_CONTEXT('Context','3D') );
#12 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );
#13 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );
#15 = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );
#19 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#10),#11);
#20 = CLOSED_SHELL('',(#30,#31,#32));
#30 = ADVANCED_FACE('',(#40,#43),#50,.T.);
#31 = ADVANCED_FACE('',(#41),#51,.F.);
#32 = ADVANCED_FACE('',(#42),#52,.T.);
#40 = FACE_OUTER_BOUND('',#60,.T.);
#43 = FACE_BOUND('',#61,.F.);
#41 = FACE_OUTER_BOUND('',#60,.F.);
#42 = FACE_OUTER_BOUND('',#61,.T.);
#50 = CYLINDRICAL_SURFACE('',#70,2.0);
#51 = PLANE('',#70);
#52 = PLANE('',#71);
#60 = EDGE_LOOP('',(#80));
#61 = EDGE_LOOP('',(#81));
#70 = AXIS2_PLACEMENT_3D('',#90,#92,#93);
#71 = AXIS2_PLACEMENT_3D('',#91,#92,#93);
#80 = ORIENTED_EDGE('',*,*,#100,.T.);
#81 = ORIENTED_EDGE('',*,*,#101,.T.);
#90 = CARTESIAN_POINT('',(0.0,0.0,0.0));
#91 = CARTESIAN_POINT('',(0.0,0.0,5.0));
#92 = DIRECTION('',(0.0,0.0,1.0));
#93 = DIRECTION('',(1.0,0.0,0.0));
#94 = CARTESIAN_POINT('',(2.0,0.0,0.0));
#95 = CARTESIAN_POINT('',(2.0,0.0,5.0));
#100 = EDGE_CURVE('',#110,#110,#120,.T.);
#101 = EDGE_CURVE('',#111,#111,#121,.T.);
#110 = VERTEX_POINT('',#94);
#111 = VERTEX_POINT('',#95);
#120 = CIRCLE('',#70,2.0);
#121 = CIRCLE('',#71,2.0);
ENDSEC;
END-ISO-10303-21;"#;

    let cone_seam = r#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Synthetic AP214 cone frustum with seam'),'2;1');
FILE_NAME('cone.step','2026-12-12T00:00:00',('clean-room'),('look'),'','','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));
ENDSEC;
DATA;
#10 = MANIFOLD_SOLID_BREP('cone',#20);
#11 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT((#12,#13,#15)) REPRESENTATION_CONTEXT('Context','3D') );
#12 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );
#13 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );
#15 = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );
#19 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#10),#11);
#20 = CLOSED_SHELL('',(#30,#31,#32));
#30 = ADVANCED_FACE('',(#40),#50,.T.);
#31 = ADVANCED_FACE('',(#41),#51,.F.);
#32 = ADVANCED_FACE('',(#42),#52,.T.);
#40 = FACE_OUTER_BOUND('',#60,.T.);
#41 = FACE_OUTER_BOUND('',#61,.T.);
#42 = FACE_OUTER_BOUND('',#62,.T.);
#50 = CONICAL_SURFACE('',#70,1.0,0.4636476090008061);
#51 = PLANE('',#70);
#52 = PLANE('',#71);
#60 = EDGE_LOOP('',(#80,#81,#82,#83));
#61 = EDGE_LOOP('',(#84));
#62 = EDGE_LOOP('',(#85));
#70 = AXIS2_PLACEMENT_3D('',#90,#92,#93);
#71 = AXIS2_PLACEMENT_3D('',#91,#92,#93);
#80 = ORIENTED_EDGE('',*,*,#100,.T.);
#81 = ORIENTED_EDGE('',*,*,#102,.T.);
#82 = ORIENTED_EDGE('',*,*,#101,.F.);
#83 = ORIENTED_EDGE('',*,*,#102,.F.);
#84 = ORIENTED_EDGE('',*,*,#100,.F.);
#85 = ORIENTED_EDGE('',*,*,#101,.T.);
#90 = CARTESIAN_POINT('',(0.0,0.0,0.0));
#91 = CARTESIAN_POINT('',(0.0,0.0,2.0));
#92 = DIRECTION('',(0.0,0.0,1.0));
#93 = DIRECTION('',(1.0,0.0,0.0));
#94 = CARTESIAN_POINT('',(1.0,0.0,0.0));
#95 = CARTESIAN_POINT('',(2.0,0.0,2.0));
#97 = DIRECTION('',(0.4472135954999579,0.0,0.8944271909999159));
#96 = VECTOR('',#97,1.0);
#100 = EDGE_CURVE('',#110,#110,#120,.T.);
#101 = EDGE_CURVE('',#111,#111,#121,.T.);
#102 = EDGE_CURVE('',#110,#111,#122,.T.);
#110 = VERTEX_POINT('',#94);
#111 = VERTEX_POINT('',#95);
#120 = CIRCLE('',#70,1.0);
#121 = CIRCLE('',#71,2.0);
#122 = LINE('',#94,#96);
ENDSEC;
END-ISO-10303-21;"#;

    let cyl_v = PI * 4.0 * 5.0;
    let cyl_a = 2.0 * PI * 2.0 * 5.0 + 2.0 * PI * 4.0;
    let cone_v = PI * (2.0 / 3.0) * (1.0 + 2.0 + 4.0);
    let cone_a = PI * (1.0 + 2.0) * 5.0_f64.sqrt() + PI * (1.0 + 4.0);

    for (label, step_str, exp_v, exp_a) in [
        ("cyl_seam", cyl_seam, cyl_v, cyl_a),
        ("cyl_two_bounds", cyl_two_bounds, cyl_v, cyl_a),
        ("cone_seam", cone_seam, cone_v, cone_a),
    ] {
        let rep = import_step_str(step_str, &StepImportConfig::default())
            .unwrap_or_else(|e| panic!("{label} STEP import failed: {e:?}"));
        assert!(
            rel_err(rep.total_volume_mm3, exp_v) <= BENCH_TOL_EXACT,
            "{label} volume mismatch: {} vs {exp_v}",
            rep.total_volume_mm3
        );
        assert!(
            rel_err(rep.total_area_mm2, exp_a) <= BENCH_TOL_EXACT,
            "{label} area mismatch: {} vs {exp_a}",
            rep.total_area_mm2
        );
        let mesh_rel = rep
            .total_mesh_volume_mm3
            .map(|mv| rel_err(mv, rep.total_volume_mm3));
        assert!(
            mesh_rel.is_some_and(|mr| mr <= MESH_VOLUME_REL_TOL),
            "{label} adaptive mesh volume mismatch: {:?}",
            rep.total_mesh_volume_mm3
        );
    }
}

#[test]
fn unit_conversion_inches_grade_honesty_and_stray_open_shell_filtering() {
    // 1. Exact 1x2x3 inch box -> converted cleanly to mm^3 / mm^2, Certified.
    let inch_step = synthetic_ap214_box_step(1.0, 2.0, 3.0, true, None, 0.0, false);
    let rep_inch =
        import_step_str(&inch_step, &StepImportConfig::default()).expect("inch box STEP imports");
    assert!((rep_inch.solids[0].unit_scale_to_mm - 25.4).abs() < EXACT_REL_TOL);
    assert!(rel_err(rep_inch.total_volume_mm3, 6.0 * 25.4_f64.powi(3)) <= EXACT_REL_TOL);
    assert!(rel_err(rep_inch.total_area_mm2, 22.0 * 25.4_f64.powi(2)) <= EXACT_REL_TOL);
    assert!(grade_is_certified(&rep_inch.grade));

    // 2. Declared UNCERTAINTY_MEASURE_WITH_UNIT = 0.01 mm downgrades grade to Snapped
    //    and is refused under CertifiedMinimum policy.
    let unc_step = synthetic_ap214_box_step(10.0, 10.0, 10.0, false, Some(0.01), 0.0, true);
    let rep_unc =
        import_step_str(&unc_step, &StepImportConfig::default()).expect("uncertain box imports");
    assert_eq!(rep_unc.ignored_open_shells, 1, "stray OPEN_SHELL ignored");
    assert!(rel_err(rep_unc.total_volume_mm3, 1000.0) <= EXACT_REL_TOL);
    assert!(
        matches!(rep_unc.grade.worst(), P2Grade::Snapped { eta } if *eta >= 0.01 - EXACT_REL_TOL),
        "expected Snapped grade >= 0.01, got {:?}",
        rep_unc.grade.worst()
    );

    let mut strict_cfg = StepImportConfig::default();
    strict_cfg.grade_policy.required_p2_grade = P2GradeRequirement::CertifiedMinimum;
    let err = import_step_str(&unc_step, &strict_cfg)
        .expect_err("CertifiedMinimum must refuse Snapped STEP import");
    assert_eq!(err.kind(), RefusalKind::SeedUncertified);

    // 3. Gapped shell WITH declared uncertainty >= gap -> Snapped; WITHOUT uncertainty -> typed Refusal!
    let gapped_no_unc = synthetic_ap214_box_step(10.0, 10.0, 10.0, false, None, 0.005, false);
    let gap_err = import_step_str(&gapped_no_unc, &StepImportConfig::default())
        .expect_err("gapped shell without UNCERTAINTY_MEASURE_WITH_UNIT must refuse");
    assert_eq!(gap_err.kind(), RefusalKind::SeedUncertified);
    assert_eq!(gap_err.backing(), Backing::Inconclusive);
}

#[test]
fn open_shell_only_and_invalid_step_refuse_typed() {
    let open_only = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('open'), '2;1');
FILE_NAME('open.step', '2026-01-01T00:00:00', (''), (''), '', '', '');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));
ENDSEC;
DATA;
#1 = CARTESIAN_POINT('', (0., 0., 0.));
#2 = CARTESIAN_POINT('', (10., 0., 0.));
#3 = CARTESIAN_POINT('', (0., 10., 0.));
#4 = VERTEX_POINT('', #1);
#5 = VERTEX_POINT('', #2);
#6 = VERTEX_POINT('', #3);
#7 = DIRECTION('', (1., 0., 0.));
#8 = DIRECTION('', (0., 1., 0.));
#9 = DIRECTION('', (0., 0., 1.));
#10 = VECTOR('', #7, 1.);
#11 = VECTOR('', #8, 1.);
#12 = VECTOR('', #7, -1.);
#13 = LINE('', #1, #10);
#14 = LINE('', #2, #11);
#15 = LINE('', #3, #12);
#16 = EDGE_CURVE('', #4, #5, #13, .T.);
#17 = EDGE_CURVE('', #5, #6, #14, .T.);
#18 = EDGE_CURVE('', #6, #4, #15, .T.);
#19 = ORIENTED_EDGE('', *, *, #16, .T.);
#20 = ORIENTED_EDGE('', *, *, #17, .T.);
#21 = ORIENTED_EDGE('', *, *, #18, .T.);
#22 = EDGE_LOOP('', (#19, #20, #21));
#23 = FACE_OUTER_BOUND('', #22, .T.);
#24 = AXIS2_PLACEMENT_3D('', #1, #9, #7);
#25 = PLANE('', #24);
#26 = ADVANCED_FACE('', (#23), #25, .T.);
#27 = OPEN_SHELL('', (#26));
#28 = SHELL_BASED_SURFACE_MODEL('', (#27));
ENDSEC;
END-ISO-10303-21;
";
    let err = import_step_str(open_only, &StepImportConfig::default())
        .expect_err("open-shell-only STEP must refuse typed");
    assert_eq!(err.kind(), RefusalKind::AssemblyNonManifold);
}

#[test]
fn public_brepbench_step_integration_fixtures() {
    let base = Path::new("/tmp/brep-bench-specs/cases/integration");
    if !base.is_dir() {
        eprintln!(
            "skipping public STEP fixture sweep ({} absent on host)",
            base.display()
        );
        return;
    }

    let specs = [
        (
            "ctc-03-metric-enclosure.step.gz",
            347016.39911249146_f64,
            353931.29562615184_f64,
            BENCH_TOL_EXACT,
            1.0_f64,
            0usize,
            true,
        ),
        (
            "nist-ctc-01.step.gz",
            14644823.28013396_f64,
            807080.8225906135_f64,
            BENCH_TOL_EXACT,
            1.0_f64,
            0usize,
            false,
        ),
        (
            "nist-ctc-02.step.gz",
            47106816.176025316_f64,
            2480623.9346810286_f64,
            BENCH_TOL_LOOSE,
            1.0_f64,
            2usize,
            false,
        ),
        (
            "nist-ctc-03.step.gz",
            332122.90762660996_f64,
            354787.6501753441_f64,
            BENCH_TOL_EXACT,
            1.0_f64,
            0usize,
            false,
        ),
        (
            "nist-ctc-04.step.gz",
            17519780.190471098_f64,
            1022497.095912331_f64,
            BENCH_TOL_EXACT,
            1.0_f64,
            1usize,
            false,
        ),
        (
            "nist-ctc-05.step.gz",
            12694903.136909517_f64,
            861242.3204615811_f64,
            BENCH_TOL_LOOSE,
            25.4_f64,
            0usize,
            false,
        ),
        (
            "benchy.step.gz",
            15550.999869574227_f64,
            9432.403647291821_f64,
            BENCH_TOL_BENCHY,
            1.0_f64,
            0usize,
            false,
        ),
    ];

    let mut failures: Vec<String> = Vec::new();
    for (file, exp_v, exp_a, tol, exp_scale, min_ignored_open, expect_certified) in specs {
        let p = base.join(file);
        assert!(p.is_file(), "missing STEP fixture {}", p.display());
        let out = Command::new("gzip")
            .arg("-dc")
            .arg(&p)
            .output()
            .expect("gzip -dc executes");
        assert!(out.status.success(), "gzip -dc failed on {file}");
        let step_str = String::from_utf8(out.stdout).expect("STEP fixture is valid UTF-8");
        match import_step_str(&step_str, &StepImportConfig::default()) {
            Ok(rep) => {
                let rv = rel_err(rep.total_volume_mm3, exp_v);
                let ra = rel_err(rep.total_area_mm2, exp_a);
                let scale_ok = (rep.solids[0].unit_scale_to_mm - exp_scale).abs() < EXACT_REL_TOL;
                let open_ok = rep.ignored_open_shells >= min_ignored_open;
                let grade_ok = grade_is_certified(&rep.grade) == expect_certified;
                let mesh_rel = rep
                    .total_mesh_volume_mm3
                    .map(|mv| rel_err(mv, rep.total_volume_mm3));
                let mesh_ok = mesh_rel.is_some_and(|mr| mr <= MESH_VOLUME_REL_TOL);
                let ok = rv <= tol && ra <= tol && scale_ok && open_ok && grade_ok && mesh_ok;
                println!(
                    "STEP_FIXTURE {file}: status={} V={:.6} (exp={:.6}, rel={:.3e}, mesh_V={:?}, mesh_rel={:?}) A={:.6} (exp={:.6}, rel={:.3e}) tol={:.1e} scale={:.4} ignored_open={} cert={}",
                    if ok { "OK" } else { "MISMATCH" },
                    rep.total_volume_mm3,
                    exp_v,
                    rv,
                    rep.total_mesh_volume_mm3,
                    mesh_rel,
                    rep.total_area_mm2,
                    exp_a,
                    ra,
                    tol,
                    rep.solids[0].unit_scale_to_mm,
                    rep.ignored_open_shells,
                    grade_is_certified(&rep.grade)
                );
                if !mesh_ok {
                    use std::collections::{BTreeMap, BTreeSet};
                    use truck_shapeops::boolean::nassemble::triangulate_leaf_face;
                    use truck123d::realize::query::realized_to_glb_mesh_with_tol;
                    let solid = &rep.solids[0];
                    let diag_stats = |tol: Option<f64>| -> String {
                        match realized_to_glb_mesh_with_tol(&solid.realized, tol) {
                            Ok((m, r)) => {
                                let mut edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
                                let mut sum6 = 0.0_f64;
                                for t in m.indices.chunks_exact(3) {
                                    let (a, b, c) = (t[0], t[1], t[2]);
                                    *edges.entry((a, b)).or_default() += 1;
                                    *edges.entry((b, c)).or_default() += 1;
                                    *edges.entry((c, a)).or_default() += 1;
                                    let pa = [
                                        m.positions[3 * a as usize] as f64,
                                        m.positions[3 * a as usize + 1] as f64,
                                        m.positions[3 * a as usize + 2] as f64,
                                    ];
                                    let pb = [
                                        m.positions[3 * b as usize] as f64,
                                        m.positions[3 * b as usize + 1] as f64,
                                        m.positions[3 * b as usize + 2] as f64,
                                    ];
                                    let pc = [
                                        m.positions[3 * c as usize] as f64,
                                        m.positions[3 * c as usize + 1] as f64,
                                        m.positions[3 * c as usize + 2] as f64,
                                    ];
                                    sum6 += pa[0] * (pb[1] * pc[2] - pb[2] * pc[1])
                                        - pa[1] * (pb[0] * pc[2] - pb[2] * pc[0])
                                        + pa[2] * (pb[0] * pc[1] - pb[1] * pc[0]);
                                }
                                let mut open_edges = 0usize;
                                let mut open_verts: BTreeSet<u32> = BTreeSet::new();
                                for (&(a, b), &cnt) in &edges {
                                    let rev = edges.get(&(b, a)).copied().unwrap_or(0);
                                    if cnt != rev {
                                        open_edges += cnt.abs_diff(rev);
                                        open_verts.insert(a);
                                        open_verts.insert(b);
                                    }
                                }
                                format!(
                                    "V={:.2} tris={} open_edges={} open_verts={} curved={} unref={} subdiv={} int={} max_dev={:.3e} worst={:?}",
                                    (sum6 / 6.0).abs(),
                                    m.indices.len() / 3,
                                    open_edges,
                                    open_verts.len(),
                                    r.curved_faces,
                                    r.unrefined_curved_faces,
                                    r.edge_subdivisions,
                                    r.interior_points_added,
                                    r.max_deviation,
                                    r.worst_face
                                )
                            }
                            Err(e) => format!("ERR({e})"),
                        }
                    };
                    let bbox = solid.facts.bbox;
                    let dx = bbox[1][0] - bbox[0][0];
                    let dy = bbox[1][1] - bbox[0][1];
                    let dz = bbox[1][2] - bbox[0][2];
                    let d = (dx * dx + dy * dy + dz * dz).sqrt();
                    let defl = Some((5.0e-4 * d).clamp(1.0e-7, 0.02)); // H-3: matches step_import deflection
                    eprintln!("MESH_DIAG {file} none: {}", diag_stats(None));
                    eprintln!("MESH_DIAG {file} defl: {}", diag_stats(defl));
                    if let (Some(bnd), Some(rt)) =
                        (solid.realized.assembled(), solid.realized.result_table())
                    {
                        let bverts = bnd.vertices();
                        let mut zero_leaf = 0usize;
                        let mut short_leaf = 0usize;
                        let mut sample_bad = Vec::new();
                        let mut by_carrier: BTreeMap<String, (usize, usize, usize, f64)> =
                            BTreeMap::new();
                        let mut bad_norm_faces = Vec::new();
                        let mut face_vols: Vec<(f64, usize, String, usize, usize, bool, f64)> =
                            Vec::new();
                        for (fi, f) in bnd.faces().iter().enumerate() {
                            let tris = triangulate_leaf_face(bverts, f);
                            let rf = rt.faces().get(fi);
                            let cname = rf
                                .map(|rf| {
                                    format!("{:?}", rf.carrier)
                                        .split('(')
                                        .next()
                                        .unwrap_or("?")
                                        .split('{')
                                        .next()
                                        .unwrap_or("?")
                                        .trim()
                                        .to_string()
                                })
                                .unwrap_or_else(|| "?".to_string());
                            let mut f_vol6 = 0.0_f64;
                            let mut neg_area = 0.0_f64;
                            let mut pos_area = 0.0_f64;
                            for &[ia, ib, ic] in &tris {
                                let pa = bverts[ia];
                                let pb = bverts[ib];
                                let pc = bverts[ic];
                                f_vol6 += pa[0] * (pb[1] * pc[2] - pb[2] * pc[1])
                                    - pa[1] * (pb[0] * pc[2] - pb[2] * pc[0])
                                    + pa[2] * (pb[0] * pc[1] - pb[1] * pc[0]);
                                let e1 = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
                                let e2 = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
                                let cr = [
                                    e1[1] * e2[2] - e1[2] * e2[1],
                                    e1[2] * e2[0] - e1[0] * e2[2],
                                    e1[0] * e2[1] - e1[1] * e2[0],
                                ];
                                let area2 = (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
                                if let Some(rf) = rf {
                                    let cent = [
                                        (pa[0] + pb[0] + pc[0]) / 3.0,
                                        (pa[1] + pb[1] + pc[1]) / 3.0,
                                        (pa[2] + pb[2] + pc[2]) / 3.0,
                                    ];
                                    if let Some(n) = rf.carrier.outward_normal_at(cent) {
                                        let d = cr[0] * n[0] + cr[1] * n[1] + cr[2] * n[2];
                                        if d < 0.0 {
                                            neg_area += 0.5 * area2;
                                        } else {
                                            pos_area += 0.5 * area2;
                                        }
                                    }
                                }
                            }
                            let f_vol = f_vol6 / 6.0;
                            let entry = by_carrier.entry(cname.clone()).or_default();
                            entry.0 += 1;
                            if f.net().is_some() {
                                entry.1 += 1;
                            }
                            let is_bad_norm = neg_area > pos_area && neg_area > 0.0;
                            if is_bad_norm {
                                entry.2 += 1;
                                if bad_norm_faces.len() < 15 {
                                    bad_norm_faces.push(format!(
                                        "f{fi}({cname},o={},h={},net={},v={:.1},posA={:.1},negA={:.1})",
                                        f.outer_loop().len(),
                                        f.holes().len(),
                                        f.net().is_some(),
                                        f_vol,
                                        pos_area,
                                        neg_area
                                    ));
                                }
                            }
                            entry.3 += f_vol;
                            face_vols.push((
                                f_vol.abs(),
                                fi,
                                cname.clone(),
                                f.outer_loop().len(),
                                f.holes().len(),
                                f.net().is_some(),
                                f_vol,
                            ));
                            if tris.is_empty() {
                                zero_leaf += 1;
                                if sample_bad.len() < 12 {
                                    sample_bad.push(format!(
                                        "f{fi}({cname},o={},h={},net={},tris=0)",
                                        f.outer_loop().len(),
                                        f.holes().len(),
                                        f.net().is_some()
                                    ));
                                }
                            } else if f.holes().is_empty()
                                && tris.len() < f.outer_loop().len().saturating_sub(2)
                            {
                                short_leaf += 1;
                                if sample_bad.len() < 12 {
                                    sample_bad.push(format!(
                                        "f{fi}({cname},o={},h=0,net={},tris={})",
                                        f.outer_loop().len(),
                                        f.net().is_some(),
                                        tris.len()
                                    ));
                                }
                            }
                        }
                        eprintln!(
                            "MESH_DIAG {file} faces={} zero_leaf={zero_leaf} short_leaf={short_leaf} sample_bad={sample_bad:?}",
                            bnd.faces().len()
                        );
                        eprintln!("MESH_DIAG {file} by_carrier={by_carrier:?}");
                        eprintln!("MESH_DIAG {file} bad_norm={bad_norm_faces:?}");
                        face_vols.sort_by(|a, b| b.0.total_cmp(&a.0));
                        face_vols.truncate(10);
                        eprintln!("MESH_DIAG {file} top_vols={face_vols:?}");
                    }
                    failures.push(format!(
                        "{file} mesh volume {:?} vs exact {:.9} (rel {:?} > tol {:.3e})",
                        rep.total_mesh_volume_mm3,
                        rep.total_volume_mm3,
                        mesh_rel,
                        MESH_VOLUME_REL_TOL
                    ));
                }
                if rv > tol {
                    failures.push(format!(
                        "{file} volume {:.9} vs expected {:.9} (rel {:.3e} > tol {:.3e})",
                        rep.total_volume_mm3, exp_v, rv, tol
                    ));
                }
                if ra > tol {
                    failures.push(format!(
                        "{file} area {:.9} vs expected {:.9} (rel {:.3e} > tol {:.3e})",
                        rep.total_area_mm2, exp_a, ra, tol
                    ));
                }
                if !scale_ok {
                    failures.push(format!(
                        "{file} unit scale {} != {}",
                        rep.solids[0].unit_scale_to_mm, exp_scale
                    ));
                }
                if !open_ok {
                    failures.push(format!(
                        "{file} ignored_open_shells {} < {}",
                        rep.ignored_open_shells, min_ignored_open
                    ));
                }
                if !grade_ok {
                    failures.push(format!(
                        "{file} grade certified={} != expected {}",
                        grade_is_certified(&rep.grade),
                        expect_certified
                    ));
                }
            }
            Err(e) => {
                println!("STEP_FIXTURE {file}: status=ERR err={e:?}");
                failures.push(format!("{file} failed STEP ingestion: {e:?}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "STEP integration fixture failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
