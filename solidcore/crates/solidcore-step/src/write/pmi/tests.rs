//! Writing PMI: a plate with three holes written with datums, sizes and positions and read back
//! by the record's reader, a file without PMI written as before, and every refusal. The
//! expected sizes are the radii the holes were cut with (3 mm and 2 mm), so a diameter reads
//! back as 6 mm and 4 mm exactly.

use solidcore_ops::boolean::boolean;
use solidcore_ops::{BooleanOp, make_box, make_cylinder};
use solidcore_record::brep::{Brep, Surface};
use solidcore_record::step::pmi::{self as read_pmi, Datum, DatumReference, Pmi, Position, Size};

use super::{Limits, Material, PmiDatum, PmiDatumRef, PmiError, PmiFace, PmiPosition, PmiSize, ProductPmi, Refusal, SizeKind, WriteError};
use crate::p21;
use crate::write::product::{ExportBody, ExportProduct, Exported, Header, products_with_face_names, products_with_pmi};

/// A 40 × 20 × 5 mm plate with two holes of radius 3 mm and one of radius 2 mm, through it.
fn plate() -> Brep {
    let mut body = make_box([0.0; 3], [40.0, 20.0, 5.0]).unwrap();
    for (x, radius) in [(10.0, 3.0), (20.0, 2.0), (30.0, 3.0)] {
        let hole = make_cylinder([x, 10.0, -1.0], radius, 7.0).unwrap();
        body = boolean(body, hole, BooleanOp::Subtract).unwrap().unwrap();
    }
    body.to_record().unwrap().0
}

/// The plate's faces: its flat faces, and its holes (each the faces of one cylinder record) with
/// their radii, in face order.
struct Faces {
    flats: Vec<usize>,
    holes: Vec<(f64, Vec<usize>)>,
}

fn faces(record: &Brep) -> Faces {
    let mut out = Faces { flats: Vec::new(), holes: Vec::new() };
    let mut cylinders: Vec<&Surface> = Vec::new();
    for (i, f) in record.faces.iter().enumerate() {
        match &f.surface {
            Surface::Plane { .. } | Surface::PlaneThrough { .. } => out.flats.push(i),
            Surface::Cylinder { radius, .. } => match cylinders.iter().position(|c| **c == f.surface) {
                Some(k) => out.holes[k].1.push(i),
                None => {
                    cylinders.push(&f.surface);
                    out.holes.push((*radius, vec![i]));
                }
            },
            other => panic!("face {i} of the plate is a {other:?}"),
        }
    }
    out
}

fn on(faces: &[usize]) -> Vec<PmiFace> {
    faces.iter().map(|&face| PmiFace { body: 0, face }).collect()
}

fn part(record: &Brep) -> Vec<ExportProduct<'_>> {
    vec![ExportProduct {
        name: "Plate".into(),
        bodies: vec![ExportBody { name: "Plate".into(), record, color: None, faces: Vec::new(), layer: String::new() }],
        children: Vec::new(),
    }]
}

fn write(record: &Brep, pmi: &[ProductPmi]) -> Result<Exported, WriteError> {
    products_with_pmi(&part(record), 0, &Header::default(), |_, _, _| String::new(), pmi)
}

/// Datum A on a flat, datum B on another, the diameter of the two 3 mm holes (+0.1/0), and a
/// position of them, a 0.2 mm cylindrical zone at maximum material to A and B.
fn plate_pmi(f: &Faces) -> ProductPmi {
    let big: Vec<Vec<PmiFace>> = f.holes.iter().filter(|(r, _)| *r == 3.0).map(|(_, h)| on(h)).collect();
    ProductPmi {
        product: 0,
        datums: vec![
            PmiDatum { name: "DA".into(), letter: "A".into(), faces: on(&f.flats[..1]) },
            PmiDatum { name: "DB".into(), letter: "B".into(), faces: on(&f.flats[1..2]) },
        ],
        sizes: vec![PmiSize {
            name: "D1".into(),
            kind: SizeKind::Diameter,
            features: big.clone(),
            limits: Some(Limits::Deviations { lower_mm: 0.0, upper_mm: 0.1 }),
        }],
        positions: vec![PmiPosition {
            name: "P1".into(),
            value_mm: 0.2,
            diameter_zone: true,
            material: Some(Material::Maximum),
            datums: vec![PmiDatumRef { letter: "A".into(), material: None }, PmiDatumRef { letter: "B".into(), material: None }],
            features: big,
        }],
    }
}

/// The plate has the faces the cases below need: holes of 3, 2 and 3 mm and flat faces.
#[test]
fn the_plate_has_its_holes() {
    let f = faces(&plate());
    assert_eq!(f.holes.iter().map(|(r, _)| *r).collect::<Vec<_>>(), vec![3.0, 2.0, 3.0]);
    assert!(f.flats.len() >= 6, "{:?}", f.flats);
}

/// What is written reads back as it was given: the faces are the written faces, and the
/// diameter is twice the radius the holes were cut with, 6 mm.
#[test]
fn a_plate_reads_back() {
    let record = plate();
    let f = faces(&record);
    let written = write(&record, &[plate_pmi(&f)]).unwrap();
    let ids = |faces: &[usize]| faces.iter().map(|&i| written.face_ids[0][0][i]).collect::<Vec<u64>>();
    let ex = p21::parse(&written.text).unwrap();
    let read = read_pmi::read(&ex).unwrap();
    let big: Vec<Vec<u64>> = f.holes.iter().filter(|(r, _)| *r == 3.0).map(|(_, h)| ids(h)).collect();
    let (a, b) = (read.datums[0].entity, read.datums[1].entity);
    assert_eq!(
        read,
        Pmi {
            datums: vec![
                Datum { entity: a, feature: read.datums[0].feature, name: "DA".into(), letter: "A".into(), faces: ids(&f.flats[..1]) },
                Datum { entity: b, feature: read.datums[1].feature, name: "DB".into(), letter: "B".into(), faces: ids(&f.flats[1..2]) },
            ],
            sizes: vec![Size {
                entity: read.sizes[0].entity,
                name: "D1".into(),
                kind: SizeKind::Diameter,
                features: big.clone(),
                nominal_mm: 6.0,
                limits: Some(Limits::Deviations { lower_mm: 0.0, upper_mm: 0.1 }),
            }],
            positions: vec![Position {
                entity: read.positions[0].entity,
                name: "P1".into(),
                value_mm: 0.2,
                diameter_zone: true,
                material: Some(Material::Maximum),
                datums: vec![
                    DatumReference { datum: a, letter: "A".into(), material: None },
                    DatumReference { datum: b, letter: "B".into(), material: None },
                ],
                features: big,
            }],
            left_out: Vec::new(),
        }
    );
    // Each face is tied to the representation its solid is in.
    let usages: Vec<&str> = ex
        .entities
        .values()
        .filter(|e| e.name() == "GEOMETRIC_ITEM_SPECIFIC_USAGE")
        .map(|e| ex.get(e.params()[3].as_ref_id().unwrap()).unwrap().name())
        .collect();
    assert_eq!(usages.len(), 2 + f.holes.iter().filter(|(r, _)| *r == 3.0).map(|(_, h)| h.len()).sum::<usize>());
    assert!(usages.iter().all(|kind| *kind == "ADVANCED_BREP_SHAPE_REPRESENTATION"), "{usages:?}");
    // The product structure reads as before.
    assert!(solidcore_record::step::product::read(&ex).is_ok());
}

/// A radius, a basic size, a tolerance class, a position with no datums and a width zone, zero
/// at maximum material, and a datum reference at a material boundary.
#[test]
fn other_forms_read_back() {
    let record = plate();
    let f = faces(&record);
    let small = on(&f.holes[1].1);
    let pmi = ProductPmi {
        product: 0,
        datums: vec![PmiDatum { name: "DC".into(), letter: "C".into(), faces: small.clone() }],
        sizes: vec![
            PmiSize { name: "R1".into(), kind: SizeKind::Radius, features: vec![small.clone()], limits: Some(Limits::Basic) },
            PmiSize {
                name: "D2".into(),
                kind: SizeKind::Diameter,
                features: vec![on(&f.holes[0].1)],
                limits: Some(Limits::Fit { deviation: "H".into(), grade: "7".into() }),
            },
        ],
        positions: vec![
            PmiPosition {
                name: "P2".into(),
                value_mm: 0.05,
                diameter_zone: false,
                material: None,
                datums: Vec::new(),
                features: vec![on(&f.holes[2].1)],
            },
            PmiPosition {
                name: "P3".into(),
                value_mm: 0.0,
                diameter_zone: true,
                material: Some(Material::Maximum),
                datums: vec![PmiDatumRef { letter: "C".into(), material: Some(Material::Least) }],
                features: vec![on(&f.holes[0].1)],
            },
        ],
    };
    let written = write(&record, &[pmi]).unwrap();
    let read = read_pmi::read(&p21::parse(&written.text).unwrap()).unwrap();
    assert_eq!(read.left_out, Vec::new());
    let sizes: Vec<_> = read.sizes.iter().map(|s| (s.name.as_str(), s.kind, s.nominal_mm, s.limits.clone())).collect();
    assert_eq!(
        sizes,
        vec![
            ("R1", SizeKind::Radius, 2.0, Some(Limits::Basic)),
            ("D2", SizeKind::Diameter, 6.0, Some(Limits::Fit { deviation: "H".into(), grade: "7".into() }))
        ]
    );
    let positions: Vec<_> = read
        .positions
        .iter()
        .map(|p| {
            (p.name.as_str(), p.value_mm, p.diameter_zone, p.material, p.datums.iter().map(|d| (d.letter.clone(), d.material)).collect::<Vec<_>>())
        })
        .collect();
    assert_eq!(
        positions,
        vec![("P2", 0.05, false, None, vec![]), ("P3", 0.0, true, Some(Material::Maximum), vec![("C".to_string(), Some(Material::Least))])]
    );
}

/// With no PMI the file is the one `products_with_face_names` writes, byte for byte.
#[test]
fn no_pmi_writes_the_same_file() {
    let record = plate();
    let without = products_with_face_names(&part(&record), 0, &Header::default(), |_, _, _| String::new()).unwrap();
    assert_eq!(write(&record, &[]).unwrap(), without);
    let empty = ProductPmi { product: 0, ..ProductPmi::default() };
    assert_eq!(write(&record, &[empty]).unwrap(), without);
}

/// Each case changes the plate's PMI in one place and is refused, naming the item and the cause;
/// nothing is written.
#[test]
fn what_cannot_be_written_is_refused() {
    let record = plate();
    let f = faces(&record);
    let item = |item: &str, refusal: Refusal| WriteError::Pmi(PmiError::Item { product: 0, item: item.into(), refusal });
    let face = |face: usize| PmiFace { body: 0, face };
    let cases: Vec<(&str, Box<dyn Fn(&mut ProductPmi)>, WriteError)> = vec![
        ("a lower-case letter", Box::new(|p| p.datums[0].letter = "a".into()), item("DA", Refusal::Letter)),
        ("three letters", Box::new(|p| p.datums[0].letter = "ABC".into()), item("DA", Refusal::Letter)),
        ("a letter twice", Box::new(|p| p.datums[1].letter = "A".into()), item("DB", Refusal::LetterTwice)),
        ("two datums on one face", Box::new(|p| p.datums[1].faces = p.datums[0].faces.clone()), item("DB", Refusal::FeatureTwice)),
        ("a name twice", Box::new(|p| p.sizes[0].name = "DA".into()), item("DA", Refusal::NameTwice)),
        ("no name", Box::new(|p| p.positions[0].name = " ".into()), item(" ", Refusal::NoName)),
        ("a datum on no face", Box::new(|p| p.datums[0].faces.clear()), item("DA", Refusal::NoFaces)),
        (
            "a face the body lacks",
            Box::new(|p| p.datums[0].faces = vec![PmiFace { body: 0, face: 999 }]),
            item("DA", Refusal::NoSuchFace(PmiFace { body: 0, face: 999 })),
        ),
        (
            "a body the part lacks",
            Box::new(|p| p.datums[0].faces = vec![PmiFace { body: 1, face: 0 }]),
            item("DA", Refusal::NoSuchFace(PmiFace { body: 1, face: 0 })),
        ),
        ("a size of no feature", Box::new(|p| p.sizes[0].features.clear()), item("D1", Refusal::NoFeature)),
    ];
    let mut cases = cases;
    let flat = f.flats[0];
    let (h0, h1, h2) = (f.holes[0].1.clone(), f.holes[1].1.clone(), f.holes[2].1.clone());
    let mixed: Vec<usize> = [h0[0], h2[0]].to_vec();
    cases.push(("a size of a flat", Box::new(move |p| p.sizes[0].features = vec![on(&[flat])]), item("D1", Refusal::NotACylinder(face(flat)))));
    let second = mixed[1];
    cases.push((
        "a feature of two holes",
        Box::new(move |p| p.sizes[0].features = vec![on(&mixed)]),
        item("D1", Refusal::NotOneCylinder(face(second))),
    ));
    let (a, b) = (h0.clone(), h1.clone());
    cases.push(("holes of two sizes", Box::new(move |p| p.sizes[0].features = vec![on(&a), on(&b)]), item("D1", Refusal::SizesDiffer)));
    let twice = h0[0];
    cases.push((
        "a face twice",
        Box::new(move |p| p.sizes[0].features = vec![on(&[twice]), on(&[twice])]),
        item("D1", Refusal::FaceTwice(face(twice))),
    ));
    cases.push((
        "reversed deviations",
        Box::new(|p| p.sizes[0].limits = Some(Limits::Deviations { lower_mm: 0.1, upper_mm: 0.0 })),
        item("D1", Refusal::Deviations),
    ));
    cases.push((
        "a deviation that is not a number",
        Box::new(|p| p.sizes[0].limits = Some(Limits::Deviations { lower_mm: 0.0, upper_mm: f64::NAN })),
        item("D1", Refusal::Deviations),
    ));
    cases.push((
        "a class of mixed case",
        Box::new(|p| p.sizes[0].limits = Some(Limits::Fit { deviation: "Js".into(), grade: "7".into() })),
        item("D1", Refusal::FitClass),
    ));
    cases.push((
        "a grade of three digits",
        Box::new(|p| p.sizes[0].limits = Some(Limits::Fit { deviation: "H".into(), grade: "100".into() })),
        item("D1", Refusal::FitClass),
    ));
    cases.push((
        "a zero tolerance with no material",
        Box::new(|p| (p.positions[0].value_mm, p.positions[0].material) = (0.0, None)),
        item("P1", Refusal::Value),
    ));
    cases.push(("a negative tolerance", Box::new(|p| p.positions[0].value_mm = -0.1), item("P1", Refusal::Value)));
    cases.push(("a tolerance that is not a number", Box::new(|p| p.positions[0].value_mm = f64::NAN), item("P1", Refusal::Value)));
    cases.push(("an undefined datum", Box::new(|p| p.positions[0].datums[1].letter = "Z".into()), item("P1", Refusal::UndefinedDatum("Z".into()))));
    cases.push(("a datum twice", Box::new(|p| p.positions[0].datums[1].letter = "A".into()), item("P1", Refusal::DatumTwice("A".into()))));
    cases.push((
        "four datums",
        Box::new(|p| p.positions[0].datums = vec![PmiDatumRef { letter: "A".into(), material: None }; 4]),
        item("P1", Refusal::DatumCount(4)),
    ));
    cases.push((
        "a position of a flat",
        Box::new(move |p| p.positions[0].features = vec![on(&[flat])]),
        item("P1", Refusal::NotACylinder(face(flat))),
    ));
    cases.push(("another product", Box::new(|p| p.product = 1), WriteError::Pmi(PmiError::Product(1))));
    for (what, change, want) in cases {
        let mut pmi = plate_pmi(&f);
        change(&mut pmi);
        assert_eq!(write(&record, &[pmi]), Err(want), "{what}");
    }
    let pmi = plate_pmi(&f);
    assert_eq!(write(&record, &[pmi.clone(), pmi]), Err(WriteError::Pmi(PmiError::ProductTwice(0))));
}

/// Every refusal names its cause in words.
#[test]
fn refusals_read_as_words() {
    let e = PmiError::Item { product: 0, item: "D1".into(), refusal: Refusal::NotACylinder(PmiFace { body: 0, face: 4 }) };
    assert_eq!(e.to_string(), "PMI item 'D1' of product 0: face 4 of body 0 is not a cylinder");
    assert_eq!(WriteError::Pmi(PmiError::Product(3)).to_string(), "PMI for product 3, which is not written");
}
