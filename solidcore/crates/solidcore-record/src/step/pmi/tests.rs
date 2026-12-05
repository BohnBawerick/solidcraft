//! The semantic PMI reader, one case at a time: datums, a diameter of a pattern of holes with
//! its limits, a position tolerance with a datum reference frame, units, and what is left out
//! and why. Lengths are the file's numbers times the unit's factor, written as the same
//! products, so every comparison is exact.
//!
//! Origin: cases of Catallax's `crates/catallax-step/tests/pmi.rs` (MIT), written as hand-made
//! files for this reader.

use std::fmt::Write as _;

use super::{
    Datum, DatumReference, Error, LeftOut, Limits, MAX_FACES, MAX_ITEMS, Material, Pmi, Position,
    Reason, Size, SizeKind, read,
};
use crate::step::p21::{self, Exchange};

fn file(data: &str) -> Exchange {
    let t = format!(
        "ISO-10303-21;\nHEADER;FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));ENDSEC;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n"
    );
    match p21::parse(&t) {
        Ok(ex) if ex.duplicates.is_empty() => ex,
        Ok(ex) => panic!("ids defined twice: {:?}\n{t}", ex.duplicates),
        Err(e) => panic!("{e}\n{t}"),
    }
}

fn pmi(data: &str) -> Pmi {
    read(&file(data)).unwrap_or_else(|e| panic!("{e}"))
}

/// Millimetres per millimetre as `units` forms it (prefix times metre).
const MM: f64 = 1e-3 * 1000.0;
/// Millimetres per inch as `units` forms it (the inch's measure times the millimetre's factor).
const INCH: f64 = 25.4 * MM;

/// A millimetre #1, an inch #2 defined from it (#3), the part's shape #4 and the representation
/// #5 its faces are in, and faces #101 to #106: two flats, then two holes of two half cylinders
/// each. The reader reads no topology, so the faces are empty.
const PART: &str = "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
#2=(CONVERSION_BASED_UNIT('INCH',#3)LENGTH_UNIT()NAMED_UNIT(*));\n\
#3=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#1);\n\
#4=PRODUCT_DEFINITION_SHAPE('','',$);\n#5=ADVANCED_BREP_SHAPE_REPRESENTATION('',(),$);\n\
#101=ADVANCED_FACE('',(),$,.T.);\n#102=ADVANCED_FACE('',(),$,.T.);\n#103=ADVANCED_FACE('',(),$,.T.);\n\
#104=ADVANCED_FACE('',(),$,.T.);\n#105=FACE_SURFACE('',(),$,.T.);\n#106=ADVANCED_FACE('',(),$,.T.);\n\
#107=EDGE_CURVE('',$,$,$,.T.);\n";

/// Datum A on the flat #101 (named `DA` by its feature) and datum B on the flat #102.
const DATUMS: &str = "#10=DATUM_FEATURE('','',#4,.T.);\n#11=GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#10,#5,#101);\n\
#12=DATUM('','',#4,.F.,'A');\n#13=SHAPE_ASPECT_RELATIONSHIP('','',#10,#12);\n#14=ID_ATTRIBUTE('DA',#10);\n\
#20=DATUM_FEATURE('','',#4,.T.);\n#21=GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#20,#5,#102);\n\
#22=DATUM('','',#4,.F.,'B');\n#23=SHAPE_ASPECT_RELATIONSHIP('','',#20,#22);\n";

/// The two holes: #30 names its faces in one usage of a set, #31 in two usages, and #32 is the
/// pattern of both.
const HOLES: &str = "#30=SHAPE_ASPECT('','',#4,.T.);\n\
#35=ITEM_IDENTIFIED_REPRESENTATION_USAGE('','',#30,#5,SET_REPRESENTATION_ITEM((#103,#104)));\n\
#31=SHAPE_ASPECT('','',#4,.T.);\n#36=GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#31,#5,#105);\n\
#37=GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#31,#5,#106);\n\
#32=COMPOSITE_GROUP_SHAPE_ASPECT('','pattern of features',#4,.T.);\n\
#33=SHAPE_ASPECT_RELATIONSHIP('','',#32,#30);\n#34=SHAPE_ASPECT_RELATIONSHIP('','',#32,#31);\n";

/// A diameter #40 of the pattern, 6 +0.1/0 mm, named `D1`.
const SIZE: &str = "#40=DIMENSIONAL_SIZE(#32,'diameter');\n#41=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#40,#42);\n\
#42=SHAPE_DIMENSION_REPRESENTATION('',(#43),$);\n\
#43=(LENGTH_MEASURE_WITH_UNIT()MEASURE_REPRESENTATION_ITEM()MEASURE_WITH_UNIT(LENGTH_MEASURE(6.),#1)REPRESENTATION_ITEM('nominal value'));\n\
#44=PLUS_MINUS_TOLERANCE(#45,#40);\n#45=TOLERANCE_VALUE(#46,#47);\n\
#46=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.),#1);\n#47=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.1),#1);\n\
#48=ID_ATTRIBUTE('D1',#40);\n";

/// A position #50 of the pattern: a 0.2 mm cylindrical zone at maximum material, to A and B at
/// maximum material boundary.
const POSITION: &str = "#50=(GEOMETRIC_TOLERANCE('P1','',#51,#32)GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE((#52))GEOMETRIC_TOLERANCE_WITH_MODIFIERS((.MAXIMUM_MATERIAL_REQUIREMENT.))POSITION_TOLERANCE());\n\
#51=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.2),#1);\n#52=DATUM_SYSTEM('A|B(M)','',#4,.F.,(#53,#54));\n\
#53=DATUM_REFERENCE_COMPARTMENT('',$,#4,.F.,#12,$);\n\
#54=DATUM_REFERENCE_COMPARTMENT('',$,#4,.F.,#22,(SIMPLE_DATUM_REFERENCE_MODIFIER(.MAXIMUM_MATERIAL_REQUIREMENT.)));\n\
#55=TOLERANCE_ZONE('','',#4,.F.,(#50),#56);\n#56=TOLERANCE_ZONE_FORM('cylindrical or circular');\n";

fn datum_a() -> Datum {
    Datum {
        entity: 12,
        feature: 10,
        name: "DA".into(),
        letter: "A".into(),
        faces: vec![101],
    }
}

fn datum_b() -> Datum {
    Datum {
        entity: 22,
        feature: 20,
        name: String::new(),
        letter: "B".into(),
        faces: vec![102],
    }
}

fn holes() -> Vec<Vec<u64>> {
    vec![vec![103, 104], vec![105, 106]]
}

fn reference(datum: u64, letter: &str, material: Option<Material>) -> DatumReference {
    DatumReference {
        datum,
        letter: letter.into(),
        material,
    }
}

/// Every case below adds to this part, so each is compared with it changed in one place.
fn full() -> Pmi {
    Pmi {
        datums: vec![datum_a(), datum_b()],
        sizes: vec![Size {
            entity: 40,
            name: "D1".into(),
            kind: SizeKind::Diameter,
            features: holes(),
            nominal_mm: 6.0 * MM,
            limits: Some(Limits::Deviations {
                lower_mm: 0.0 * MM,
                upper_mm: 0.1 * MM,
            }),
        }],
        positions: vec![Position {
            entity: 50,
            name: "P1".into(),
            value_mm: 0.2 * MM,
            diameter_zone: true,
            material: Some(Material::Maximum),
            datums: vec![
                reference(12, "A", None),
                reference(22, "B", Some(Material::Maximum)),
            ],
            features: holes(),
        }],
        left_out: Vec::new(),
    }
}

fn left_out(entity: u64, kind: &str, reason: Reason) -> LeftOut {
    LeftOut {
        entity,
        kind: kind.into(),
        reason,
    }
}

/// Two datums, a diameter of a pattern of two holes with its limits, and a position of the
/// pattern to both datums, read whole.
#[test]
fn datums_a_diameter_and_a_position() {
    assert_eq!(pmi(&[PART, DATUMS, HOLES, SIZE, POSITION].concat()), full());
}

/// A file with no PMI reads as none.
#[test]
fn no_pmi() {
    assert_eq!(pmi(PART), Pmi::default());
}

/// Lengths in inches are the file's numbers times the inch: a radius of one hole, and a
/// position with no datums, no modifier and no zone (a width, not a diameter).
#[test]
fn inches_a_radius_and_a_plain_position() {
    let data = "#40=DIMENSIONAL_SIZE(#30,'radius');\n#41=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#40,#42);\n\
#42=SHAPE_DIMENSION_REPRESENTATION('',(#43),$);\n#43=MEASURE_REPRESENTATION_ITEM('nominal value',POSITIVE_LENGTH_MEASURE(0.125),#2);\n\
#50=POSITION_TOLERANCE('','',#51,#31);\n#51=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.002),#2);\n#52=ID_ATTRIBUTE('P2',#50);\n";
    assert_eq!(
        pmi(&[PART, HOLES, data].concat()),
        Pmi {
            sizes: vec![Size {
                entity: 40,
                name: String::new(),
                kind: SizeKind::Radius,
                features: vec![vec![103, 104]],
                nominal_mm: 0.125 * INCH,
                limits: None
            }],
            positions: vec![Position {
                entity: 50,
                name: "P2".into(),
                value_mm: 0.002 * INCH,
                diameter_zone: false,
                material: None,
                datums: Vec::new(),
                features: vec![vec![105, 106]],
            }],
            ..Pmi::default()
        }
    );
}

/// A tolerance class written whole in one field or split over two, and a basic size.
#[test]
fn fits_and_a_basic_size() {
    let size = |id: u64, extra: &str| {
        format!(
            "#{id}=DIMENSIONAL_SIZE(#30,'diameter');\n#{}=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#{id},#{});\n#{}=SHAPE_DIMENSION_REPRESENTATION('',(#{}{extra}),$);\n#{}=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(6.),#1);\n",
            id + 1,
            id + 2,
            id + 2,
            id + 3,
            id + 3
        )
    };
    let mut t = [PART, HOLES].concat();
    t += &size(60, "");
    t += "#64=PLUS_MINUS_TOLERANCE(#65,#60);\n#65=LIMITS_AND_FITS('H7','hole','','');\n";
    t += &size(70, "");
    t += "#74=PLUS_MINUS_TOLERANCE(#75,#70);\n#75=LIMITS_AND_FITS('h','shaft','6','');\n";
    t += &size(80, ",#84");
    t += "#84=DESCRIPTIVE_REPRESENTATION_ITEM('dimensional note','theoretical');\n";
    let one = |entity: u64, limits: Limits| Size {
        entity,
        name: String::new(),
        kind: SizeKind::Diameter,
        features: vec![vec![103, 104]],
        nominal_mm: 6.0 * MM,
        limits: Some(limits),
    };
    assert_eq!(
        pmi(&t).sizes,
        vec![
            one(
                60,
                Limits::Fit {
                    deviation: "H".into(),
                    grade: "7".into()
                }
            ),
            one(
                70,
                Limits::Fit {
                    deviation: "h".into(),
                    grade: "6".into()
                }
            ),
            one(80, Limits::Basic),
        ]
    );
}

/// Ranked datum references, as files written before datum systems state them, read in order of
/// precedence; precedences that are not 1, 2, 3 are refused.
#[test]
fn ranked_datum_references() {
    let position = |first: i64| {
        format!(
            "#50=(GEOMETRIC_TOLERANCE('P1','',#51,#32)GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE((#52,#53))POSITION_TOLERANCE());\n\
#51=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.2),#1);\n#52=DATUM_REFERENCE(2,#22);\n#53=DATUM_REFERENCE({first},#12);\n"
        )
    };
    let read = pmi(&[PART, DATUMS, HOLES, &position(1)].concat());
    assert_eq!(
        read.positions.first().map(|p| p.datums.clone()),
        Some(vec![reference(12, "A", None), reference(22, "B", None)])
    );
    let read = pmi(&[PART, DATUMS, HOLES, &position(3)].concat());
    assert_eq!(
        read.left_out,
        vec![left_out(50, "GEOMETRIC_TOLERANCE", Reason::Precedence)]
    );
}

/// Each case adds to the full part, or changes it, and the one entity it touches is left out
/// with the reason; everything else reads as before.
#[test]
fn what_is_left_out_says_why() {
    let cases: Vec<(&str, String, Pmi)> = vec![
        (
            "another tolerance",
            "#60=FLATNESS_TOLERANCE('F1','',#51,#10);\n".into(),
            Pmi { left_out: vec![left_out(60, "FLATNESS_TOLERANCE", Reason::NotRead("a FLATNESS_TOLERANCE".into()))], ..full() },
        ),
        (
            "a location",
            "#60=DIMENSIONAL_LOCATION('linear distance','',#10,#20);\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_LOCATION", Reason::NotRead("a DIMENSIONAL_LOCATION".into()))], ..full() },
        ),
        (
            "a length",
            "#60=DIMENSIONAL_SIZE(#30,'length');\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::NotRead("a 'length' DIMENSIONAL_SIZE".into()))], ..full() },
        ),
        (
            "a projected zone",
            "#60=POSITION_TOLERANCE('P2','',#51,#30);\n#61=TOLERANCE_ZONE('','',#4,.F.,(#60),#56);\n#62=PROJECTED_ZONE_DEFINITION(#61,(#30),#51);\n".into(),
            Pmi { left_out: vec![left_out(60, "POSITION_TOLERANCE", Reason::Zone("projected or otherwise defined".into()))], ..full() },
        ),
        (
            "a spherical zone",
            "#60=POSITION_TOLERANCE('P2','',#51,#30);\n#61=TOLERANCE_ZONE('','',#4,.F.,(#60),#62);\n#62=TOLERANCE_ZONE_FORM('spherical');\n".into(),
            Pmi { left_out: vec![left_out(60, "POSITION_TOLERANCE", Reason::Zone("'spherical'".into()))], ..full() },
        ),
        (
            "two zones",
            "#60=POSITION_TOLERANCE('P2','',#51,#30);\n#61=TOLERANCE_ZONE('','',#4,.F.,(#60),#56);\n#62=TOLERANCE_ZONE('','',#4,.F.,(#60),#56);\n".into(),
            Pmi { left_out: vec![left_out(60, "POSITION_TOLERANCE", Reason::Zones(2))], ..full() },
        ),
        (
            "a modifier not read",
            "#60=(GEOMETRIC_TOLERANCE('P2','',#51,#30)GEOMETRIC_TOLERANCE_WITH_MODIFIERS((.FREE_STATE.))POSITION_TOLERANCE());\n".into(),
            Pmi { left_out: vec![left_out(60, "GEOMETRIC_TOLERANCE", Reason::Modifier("FREE_STATE".into()))], ..full() },
        ),
        (
            "two material modifiers",
            "#60=(GEOMETRIC_TOLERANCE('P2','',#51,#30)GEOMETRIC_TOLERANCE_WITH_MODIFIERS((.MAXIMUM_MATERIAL_REQUIREMENT.,.LEAST_MATERIAL_REQUIREMENT.))POSITION_TOLERANCE());\n".into(),
            Pmi { left_out: vec![left_out(60, "GEOMETRIC_TOLERANCE", Reason::TwoMaterials)], ..full() },
        ),
        (
            "a position that is also another kind",
            "#60=(GEOMETRIC_TOLERANCE('P2','',#51,#30)POSITION_TOLERANCE()UNEQUALLY_DISPOSED_GEOMETRIC_TOLERANCE(#51));\n".into(),
            Pmi { left_out: vec![left_out(60, "GEOMETRIC_TOLERANCE", Reason::AlsoA("UNEQUALLY_DISPOSED_GEOMETRIC_TOLERANCE".into()))], ..full() },
        ),
        (
            "a position on the whole part",
            "#60=POSITION_TOLERANCE('P2','',#51,#4);\n".into(),
            Pmi { left_out: vec![left_out(60, "POSITION_TOLERANCE", Reason::WholePart)], ..full() },
        ),
        (
            "a datum reference that is not a datum",
            "#60=(GEOMETRIC_TOLERANCE('P2','',#51,#30)GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE((#61))POSITION_TOLERANCE());\n#61=DATUM_SYSTEM('','',#4,.F.,(#62));\n#62=DATUM_REFERENCE_COMPARTMENT('',$,#4,.F.,#10,$);\n".into(),
            Pmi { left_out: vec![left_out(60, "GEOMETRIC_TOLERANCE", Reason::NotOneDatum(10))], ..full() },
        ),
        (
            "a datum referred to twice",
            "#60=(GEOMETRIC_TOLERANCE('P2','',#51,#30)GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE((#61))POSITION_TOLERANCE());\n#61=DATUM_SYSTEM('','',#4,.F.,(#53,#53));\n".into(),
            Pmi { left_out: vec![left_out(60, "GEOMETRIC_TOLERANCE", Reason::RepeatedDatum("A".into()))], ..full() },
        ),
        (
            "four datum references",
            "#60=(GEOMETRIC_TOLERANCE('P2','',#51,#30)GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE((#61))POSITION_TOLERANCE());\n#61=DATUM_SYSTEM('','',#4,.F.,(#53,#54,#53,#54));\n".into(),
            Pmi { left_out: vec![left_out(60, "GEOMETRIC_TOLERANCE", Reason::DatumCount(4))], ..full() },
        ),
        (
            "a datum on an edge",
            "#60=DATUM_FEATURE('','',#4,.T.);\n#61=GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#60,#5,#107);\n#62=DATUM('','',#4,.F.,'C');\n#63=SHAPE_ASPECT_RELATIONSHIP('','',#60,#62);\n".into(),
            Pmi { left_out: vec![left_out(62, "DATUM", Reason::NotAFace { entity: 107, kind: "EDGE_CURVE".into() })], ..full() },
        ),
        (
            "a datum set up by targets",
            "#60=PLACED_DATUM_TARGET_FEATURE('','point',#4,.T.,'1');\n#62=DATUM('','',#4,.F.,'C');\n#63=SHAPE_ASPECT_RELATIONSHIP('','',#60,#62);\n".into(),
            Pmi {
                left_out: vec![
                    left_out(60, "PLACED_DATUM_TARGET_FEATURE", Reason::NotRead("a PLACED_DATUM_TARGET_FEATURE".into())),
                    left_out(62, "DATUM", Reason::Targets),
                ],
                ..full()
            },
        ),
        (
            "a datum with no feature",
            "#62=DATUM('','',#4,.F.,'C');\n".into(),
            Pmi { left_out: vec![left_out(62, "DATUM", Reason::DatumFeatures(0))], ..full() },
        ),
        (
            "a datum with no letter",
            "#60=DATUM_FEATURE('','',#4,.T.);\n#61=GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#60,#5,#103);\n#62=DATUM('','',#4,.F.,'');\n#63=SHAPE_ASPECT_RELATIONSHIP('','',#60,#62);\n".into(),
            Pmi { left_out: vec![left_out(62, "DATUM", Reason::NoLetter)], ..full() },
        ),
        (
            "a datum on each feature of a pattern",
            "#60=(COMPOSITE_GROUP_SHAPE_ASPECT()DATUM_FEATURE()SHAPE_ASPECT('','',#4,.T.));\n#61=SHAPE_ASPECT_RELATIONSHIP('','',#60,#30);\n#64=SHAPE_ASPECT_RELATIONSHIP('','',#60,#31);\n#62=DATUM('','',#4,.F.,'C');\n#63=SHAPE_ASPECT_RELATIONSHIP('','',#60,#62);\n".into(),
            Pmi { left_out: vec![left_out(62, "DATUM", Reason::DatumOnPattern)], ..full() },
        ),
        (
            "a size on a missing feature",
            "#60=DIMENSIONAL_SIZE(#999,'diameter');\n#61=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#60,#42);\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::Missing(999))], ..full() },
        ),
        (
            "a size on a feature with no face",
            "#60=DIMENSIONAL_SIZE(#61,'diameter');\n#61=SHAPE_ASPECT('','',#4,.T.);\n#62=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#60,#42);\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::NoFace(61))], ..full() },
        ),
        (
            "a size on a centre plane",
            "#60=DIMENSIONAL_SIZE(#61,'diameter');\n#61=CENTRE_OF_SYMMETRY('','',#4,.F.);\n#62=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#60,#42);\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::Aspect { entity: 61, kind: "CENTRE_OF_SYMMETRY".into() })], ..full() },
        ),
        (
            "a size with no value",
            "#60=DIMENSIONAL_SIZE(#30,'diameter');\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::Nominals(0))], ..full() },
        ),
        (
            "a size given as limit values",
            "#60=DIMENSIONAL_SIZE(#30,'diameter');\n#61=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#60,#62);\n#62=SHAPE_DIMENSION_REPRESENTATION('',(#63,#64),$);\n#63=MEASURE_REPRESENTATION_ITEM('upper limit',LENGTH_MEASURE(6.1),#1);\n#64=MEASURE_REPRESENTATION_ITEM('lower limit',LENGTH_MEASURE(6.),#1);\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::LimitValues)], ..full() },
        ),
        (
            "a reference size",
            "#60=DIMENSIONAL_SIZE(#30,'diameter');\n#61=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#60,#62);\n#62=SHAPE_DIMENSION_REPRESENTATION('',(#43,#63),$);\n#63=DESCRIPTIVE_REPRESENTATION_ITEM('dimensional note','auxiliary');\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::Note("auxiliary".into()))], ..full() },
        ),
        (
            "a basic size with limits",
            "#60=DIMENSIONAL_SIZE(#30,'diameter');\n#61=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#60,#62);\n#62=SHAPE_DIMENSION_REPRESENTATION('',(#43,#63),$);\n#63=DESCRIPTIVE_REPRESENTATION_ITEM('dimensional note','theoretical');\n#64=PLUS_MINUS_TOLERANCE(#45,#60);\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::BasicWithLimits)], ..full() },
        ),
        (
            "a size in an angle unit",
            "#60=DIMENSIONAL_SIZE(#30,'diameter');\n#61=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#60,#62);\n#62=SHAPE_DIMENSION_REPRESENTATION('',(#63),$);\n#63=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(6.),#64);\n#64=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::Unit(64))], ..full() },
        ),
        (
            "a size of zero",
            "#60=DIMENSIONAL_SIZE(#30,'diameter');\n#61=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#60,#62);\n#62=SHAPE_DIMENSION_REPRESENTATION('',(#46),$);\n".into(),
            Pmi { left_out: vec![left_out(60, "DIMENSIONAL_SIZE", Reason::Malformed { entity: 46, what: "expected a size above zero" })], ..full() },
        ),
    ];
    for (what, extra, want) in cases {
        assert_eq!(
            pmi(&[PART, DATUMS, HOLES, SIZE, POSITION, &extra].concat()),
            want,
            "{what}"
        );
    }
}

/// Every reason names its cause in words.
#[test]
fn reasons_read_as_words() {
    assert_eq!(
        Reason::NotAFace {
            entity: 107,
            kind: "EDGE_CURVE".into()
        }
        .to_string(),
        "it is attached to #107, a EDGE_CURVE, not to a face"
    );
    assert_eq!(
        Reason::Zone("'spherical'".into()).to_string(),
        "its tolerance zone is 'spherical'"
    );
    assert_eq!(
        Error::TooManyItems.to_string(),
        format!("the file has more than {MAX_ITEMS} PMI entities")
    );
}

/// More PMI entities than `MAX_ITEMS` refuse the read before any is followed.
#[test]
fn too_many_items_are_refused() {
    let mut t = String::from(PART);
    for i in 0..=MAX_ITEMS {
        let _ = writeln!(t, "#{}=DATUM('','',#4,.F.,'A');", 1000 + i);
    }
    assert_eq!(read(&file(&t)), Err(Error::TooManyItems));
}

/// A datum on more than `MAX_FACES` faces is left out; nothing is allocated from the count.
#[test]
fn too_many_faces_are_left_out() {
    let mut t = [PART, "#60=DATUM_FEATURE('','',#4,.T.);\n#62=DATUM('','',#4,.F.,'C');\n#63=SHAPE_ASPECT_RELATIONSHIP('','',#60,#62);\n#61=ITEM_IDENTIFIED_REPRESENTATION_USAGE('','',#60,#5,SET_REPRESENTATION_ITEM(("].concat();
    for i in 0..=MAX_FACES {
        let _ = write!(t, "{}#{}", if i == 0 { "" } else { "," }, 1000 + i);
    }
    t += ")));\n";
    for i in 0..=MAX_FACES {
        let _ = writeln!(t, "#{}=ADVANCED_FACE('',(),$,.T.);", 1000 + i);
    }
    assert_eq!(
        pmi(&t).left_out,
        vec![left_out(62, "DATUM", Reason::TooManyFaces)]
    );
}
