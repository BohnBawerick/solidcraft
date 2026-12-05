//! Writing the semantic manufacturing information (PMI) of a part as AP242 entities: datum
//! features, the diameter or radius of round features, and position tolerances, in the forms
//! of the CAx-IF recommended practices for the representation of PMI in AP242, which
//! `solidcore_record::step::pmi` reads back. Symbols, leaders and saved views (graphic PMI) are
//! not written: they are a drawing's.
//!
//! A size states no value of its own: the writer measures it from the faces it is on, so a
//! file never states a size the solid does not have. Every face of a sized (or positioned)
//! feature must be a cylinder in its record, and the faces of one feature the same cylinder,
//! frame and radius compared exactly; the value written is that radius, or twice it (exact in
//! binary floating point) for a diameter. A feature whose faces are not one cylinder record is
//! refused with the face that differs: deciding that two cylinder records are the same surface
//! by measuring would be the kernel's, and is not done here.
//!
//! Each feature is one `SHAPE_ASPECT` (a datum's a `DATUM_FEATURE`), tied to each of its faces by
//! a `GEOMETRIC_ITEM_SPECIFIC_USAGE` that names the representation the face's solid or sheet is
//! in, and shared by every item on the same faces; a pattern is a
//! `COMPOSITE_GROUP_SHAPE_ASPECT` of its features. A size is a `DIMENSIONAL_SIZE` with its
//! nominal value and, where given, a `PLUS_MINUS_TOLERANCE`. A position is a `POSITION_TOLERANCE`
//! (a complex instance with its datum system and material modifier when it has them), with a
//! cylindrical `TOLERANCE_ZONE` when its zone is a diameter. Items are named by `ID_ATTRIBUTE`
//! (a tolerance by its own name).
//!
//! Everything is checked ([`check`]) before anything is written, and a refusal names the
//! item and the cause ([`PmiError`]).
//!
//! Origin: Catallax's `crates/catallax-step/src/pmi.rs` and `pmi/write.rs` (MIT, by Pedro De
//! Paiva), cut down to datums, sizes and position tolerances and written on this crate's
//! [`Writer`] and the record's faces.

use std::collections::{BTreeMap, BTreeSet};

use solidcore_record::brep::{Brep, Shell, Surface};
pub use solidcore_record::step::pmi::{Limits, Material, SizeKind};

use super::Writer;
use super::topology;
use crate::p21::Param;

/// A face of a part: its body (an index into the product's bodies) and its record face index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PmiFace {
    /// The body, an index into [`super::product::ExportProduct::bodies`].
    pub body: usize,
    /// The face, an index into that body's record faces.
    pub face: usize,
}

/// A datum: its letter and the faces of the feature that establishes it.
#[derive(Clone, Debug, PartialEq)]
pub struct PmiDatum {
    /// The item's name in the part, written as the datum feature's `ID_ATTRIBUTE`.
    pub name: String,
    /// The letter: one or two capital letters.
    pub letter: String,
    /// The faces of the datum feature.
    pub faces: Vec<PmiFace>,
}

/// The diameter or radius of a round feature, or of every feature of a pattern. Its value is
/// measured from the faces.
#[derive(Clone, Debug, PartialEq)]
pub struct PmiSize {
    /// The item's name in the part, written as the dimension's `ID_ATTRIBUTE`.
    pub name: String,
    /// Diameter or radius.
    pub kind: SizeKind,
    /// The features, each the faces of one cylinder. Several are a pattern of equal size.
    pub features: Vec<Vec<PmiFace>>,
    /// The limits, or `None` for a size under the part's general tolerance.
    pub limits: Option<Limits>,
}

/// One compartment of a position's datum reference frame.
#[derive(Clone, Debug, PartialEq)]
pub struct PmiDatumRef {
    /// The datum's letter: one of the part's datums.
    pub letter: String,
    /// A material boundary on the reference, if it has one.
    pub material: Option<Material>,
}

/// A position tolerance on round features.
#[derive(Clone, Debug, PartialEq)]
pub struct PmiPosition {
    /// The item's name in the part, written as the tolerance's name.
    pub name: String,
    /// The width (or diameter) of the zone in millimetres: above zero, or zero at maximum
    /// material.
    pub value_mm: f64,
    /// The zone is a cylinder and the value its diameter.
    pub diameter_zone: bool,
    /// The material condition the tolerance applies at, if any.
    pub material: Option<Material>,
    /// The datum references, primary first: at most three, each letter once.
    pub datums: Vec<PmiDatumRef>,
    /// The features, each the faces of one cylinder. Several are a pattern.
    pub features: Vec<Vec<PmiFace>>,
}

/// The PMI of one product.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProductPmi {
    /// The product, an index into the products written.
    pub product: usize,
    /// Its datums.
    pub datums: Vec<PmiDatum>,
    /// Its sizes.
    pub sizes: Vec<PmiSize>,
    /// Its position tolerances.
    pub positions: Vec<PmiPosition>,
}

/// Why an item cannot be written.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// An item with an empty name.
    NoName,
    /// A name another item of the part has.
    NameTwice,
    /// A datum letter that is not one or two capital letters.
    Letter,
    /// A letter another datum of the part has.
    LetterTwice,
    /// A datum on the faces another datum is on.
    FeatureTwice,
    /// A size or position with no feature.
    NoFeature,
    /// A feature with no face.
    NoFaces,
    /// A face the item names twice.
    FaceTwice(PmiFace),
    /// A face the product's bodies do not have.
    NoSuchFace(PmiFace),
    /// A face no shell of its body lists, so it is not written.
    FaceNotWritten(PmiFace),
    /// A face of a sized or positioned feature that is not a cylinder.
    NotACylinder(PmiFace),
    /// A face of a feature on another cylinder than the feature's first face.
    NotOneCylinder(PmiFace),
    /// A pattern whose features differ in radius.
    SizesDiffer,
    /// Deviations that are not finite, or not above one another.
    Deviations,
    /// A tolerance class that is not one or two letters and a one- or two-digit grade.
    FitClass,
    /// A tolerance value that is not a finite number above zero (zero only at maximum material).
    Value,
    /// A datum reference to a letter no datum of the part has.
    UndefinedDatum(String),
    /// More than three datum references.
    DatumCount(usize),
    /// A datum referred to twice.
    DatumTwice(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let face = |p: &PmiFace| format!("face {} of body {}", p.face, p.body);
        match self {
            Self::NoName => f.write_str("it has no name"),
            Self::NameTwice => f.write_str("another item of the part has its name"),
            Self::Letter => f.write_str("a datum letter is one or two capital letters"),
            Self::LetterTwice => f.write_str("another datum of the part has its letter"),
            Self::FeatureTwice => f.write_str("another datum is on the same faces"),
            Self::NoFeature => f.write_str("it names no feature"),
            Self::NoFaces => f.write_str("a feature has no face"),
            Self::FaceTwice(p) => write!(f, "it names {} twice", face(p)),
            Self::NoSuchFace(p) => write!(f, "the part has no {}", face(p)),
            Self::FaceNotWritten(p) => write!(f, "{} is in no shell, so it is not written", face(p)),
            Self::NotACylinder(p) => write!(f, "{} is not a cylinder", face(p)),
            Self::NotOneCylinder(p) => write!(f, "{} is not on the cylinder of its feature's first face", face(p)),
            Self::SizesDiffer => f.write_str("the features of the pattern differ in radius"),
            Self::Deviations => f.write_str("the deviations must be finite, the upper above the lower"),
            Self::FitClass => f.write_str("a tolerance class is one or two letters and a grade of one or two digits"),
            Self::Value => f.write_str("the tolerance must be a finite number above zero, or zero at maximum material"),
            Self::UndefinedDatum(l) => write!(f, "datum {l} is not defined in the part"),
            Self::DatumCount(n) => write!(f, "it refers to {n} datums, at most three"),
            Self::DatumTwice(l) => write!(f, "it refers to datum {l} twice"),
        }
    }
}

/// Why products with PMI cannot be written.
#[derive(Clone, Debug, PartialEq)]
pub enum WriteError {
    /// The products themselves ([`super::product::products`]'s errors).
    Export(super::product::ExportError),
    /// Their PMI.
    Pmi(PmiError),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Export(e) => e.fmt(f),
            Self::Pmi(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for WriteError {}

/// Why a part's PMI cannot be written.
#[derive(Clone, Debug, PartialEq)]
pub enum PmiError {
    /// PMI for a product that is not written (not one of the products, or not reached from the
    /// root).
    Product(usize),
    /// Two sets of PMI for one product.
    ProductTwice(usize),
    /// An item that cannot be written.
    Item {
        /// The product.
        product: usize,
        /// The item's name.
        item: String,
        /// Why.
        refusal: Refusal,
    },
}

impl std::fmt::Display for PmiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Product(p) => write!(f, "PMI for product {p}, which is not written"),
            Self::ProductTwice(p) => write!(f, "two sets of PMI for product {p}"),
            Self::Item { product, item, refusal } => write!(f, "PMI item '{item}' of product {product}: {refusal}"),
        }
    }
}

impl std::error::Error for PmiError {}

/// A part's PMI, checked, with each size's measured value.
pub(crate) struct Checked<'a> {
    pub(crate) pmi: &'a ProductPmi,
    /// The value of each size, in millimetres, in the order of the sizes.
    nominals: Vec<f64>,
    /// The faces in a sheet (an open shell), not a solid: their representation differs.
    in_sheets: BTreeSet<PmiFace>,
}

fn refuse(product: usize, item: &str, refusal: Refusal) -> PmiError {
    PmiError::Item { product, item: item.to_string(), refusal }
}

/// The faces of a body that lie in a sheet, and those any shell lists.
fn shells_of(record: &Brep) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let sheets: BTreeSet<usize> = topology::layout(record).map(|l| l.sheets.iter().map(|s| *s as usize).collect()).unwrap_or_default();
    let (mut in_sheets, mut listed) = (BTreeSet::new(), BTreeSet::new());
    for (si, shell) in record.shells.iter().enumerate() {
        if let Shell::Faces { faces, .. } = shell {
            for f in faces {
                listed.insert(f.face as usize);
                if sheets.contains(&si) {
                    in_sheets.insert(f.face as usize);
                }
            }
        }
    }
    (in_sheets, listed)
}

/// Checks the faces of one feature and returns the cylinder they lie on when `round`.
fn feature<'r>(
    faces: &[PmiFace],
    records: &[&'r Brep],
    listed: &[BTreeSet<usize>],
    used: &mut BTreeSet<PmiFace>,
    round: bool,
) -> Result<Option<&'r Surface>, Refusal> {
    if faces.is_empty() {
        return Err(Refusal::NoFaces);
    }
    let mut cylinder = None;
    for &p in faces {
        let face = records.get(p.body).and_then(|r| r.faces.get(p.face)).ok_or(Refusal::NoSuchFace(p))?;
        if !listed.get(p.body).is_some_and(|l| l.contains(&p.face)) {
            return Err(Refusal::FaceNotWritten(p));
        }
        if !used.insert(p) {
            return Err(Refusal::FaceTwice(p));
        }
        if round {
            if !matches!(face.surface, Surface::Cylinder { .. }) {
                return Err(Refusal::NotACylinder(p));
            }
            match cylinder {
                None => cylinder = Some(&face.surface),
                Some(first) if *first == face.surface => {}
                Some(_) => return Err(Refusal::NotOneCylinder(p)),
            }
        }
    }
    Ok(cylinder)
}

fn radius(s: &Surface) -> Option<f64> {
    match s {
        Surface::Cylinder { radius, .. } => Some(*radius),
        _ => None,
    }
}

/// The features of a size or position, each one cylinder; their radii.
fn round_features(features: &[Vec<PmiFace>], records: &[&Brep], listed: &[BTreeSet<usize>]) -> Result<Vec<f64>, Refusal> {
    if features.is_empty() {
        return Err(Refusal::NoFeature);
    }
    let mut used = BTreeSet::new();
    let mut radii = Vec::new();
    for f in features {
        let s = feature(f, records, listed, &mut used, true)?;
        radii.push(s.and_then(radius).ok_or(Refusal::NoFaces)?);
    }
    Ok(radii)
}

fn check_limits(limits: Option<&Limits>) -> Result<(), Refusal> {
    match limits {
        None | Some(Limits::Basic) => Ok(()),
        Some(Limits::Deviations { lower_mm, upper_mm }) => {
            if lower_mm.is_finite() && upper_mm.is_finite() && upper_mm > lower_mm {
                Ok(())
            } else {
                Err(Refusal::Deviations)
            }
        }
        Some(Limits::Fit { deviation, grade }) => {
            let letters = (1..=2).contains(&deviation.len())
                && (deviation.bytes().all(|b| b.is_ascii_uppercase()) || deviation.bytes().all(|b| b.is_ascii_lowercase()));
            let digits = (1..=2).contains(&grade.len()) && grade.bytes().all(|b| b.is_ascii_digit());
            if letters && digits { Ok(()) } else { Err(Refusal::FitClass) }
        }
    }
}

/// Checks every product's PMI against the products and their records, and measures each size.
/// `reached` says which products are written.
pub(crate) fn check<'a>(
    products: &[super::product::ExportProduct<'_>],
    reached: &[bool],
    pmi: &'a [ProductPmi],
) -> Result<Vec<Checked<'a>>, PmiError> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for part in pmi {
        let pi = part.product;
        let Some(product) = products.get(pi).filter(|_| reached.get(pi).copied().unwrap_or(false)) else {
            return Err(PmiError::Product(pi));
        };
        if !seen.insert(pi) {
            return Err(PmiError::ProductTwice(pi));
        }
        let records: Vec<&Brep> = product.bodies.iter().map(|b| b.record).collect();
        let shells: Vec<(BTreeSet<usize>, BTreeSet<usize>)> = records.iter().map(|r| shells_of(r)).collect();
        let listed: Vec<BTreeSet<usize>> = shells.iter().map(|(_, l)| l.clone()).collect();
        let mut names = BTreeSet::new();
        let mut name = |n: &str| {
            if n.trim().is_empty() {
                Err(Refusal::NoName)
            } else if !names.insert(n.to_string()) {
                Err(Refusal::NameTwice)
            } else {
                Ok(())
            }
        };
        let mut letters = BTreeSet::new();
        let mut datum_faces = BTreeSet::new();
        for d in &part.datums {
            let r = |refusal| refuse(pi, &d.name, refusal);
            name(&d.name).map_err(r)?;
            if !((1..=2).contains(&d.letter.len()) && d.letter.bytes().all(|b| b.is_ascii_uppercase())) {
                return Err(r(Refusal::Letter));
            }
            if !letters.insert(d.letter.as_str()) {
                return Err(r(Refusal::LetterTwice));
            }
            feature(&d.faces, &records, &listed, &mut BTreeSet::new(), false).map_err(r)?;
            let key: BTreeSet<PmiFace> = d.faces.iter().copied().collect();
            if !datum_faces.insert(key) {
                return Err(r(Refusal::FeatureTwice));
            }
        }
        let mut nominals = Vec::new();
        for s in &part.sizes {
            let r = |refusal| refuse(pi, &s.name, refusal);
            name(&s.name).map_err(r)?;
            let radii = round_features(&s.features, &records, &listed).map_err(r)?;
            let first = radii.first().copied().ok_or(Refusal::NoFeature).map_err(r)?;
            if radii.iter().any(|x| *x != first) {
                return Err(r(Refusal::SizesDiffer));
            }
            check_limits(s.limits.as_ref()).map_err(r)?;
            nominals.push(match s.kind {
                SizeKind::Radius => first,
                SizeKind::Diameter => 2.0 * first,
            });
        }
        for p in &part.positions {
            let r = |refusal| refuse(pi, &p.name, refusal);
            name(&p.name).map_err(r)?;
            let zero_at_maximum = p.value_mm == 0.0 && p.material == Some(Material::Maximum);
            if !(p.value_mm.is_finite() && (p.value_mm > 0.0 || zero_at_maximum)) {
                return Err(r(Refusal::Value));
            }
            if p.datums.len() > 3 {
                return Err(r(Refusal::DatumCount(p.datums.len())));
            }
            let mut referred = BTreeSet::new();
            for d in &p.datums {
                if !letters.contains(d.letter.as_str()) {
                    return Err(r(Refusal::UndefinedDatum(d.letter.clone())));
                }
                if !referred.insert(d.letter.as_str()) {
                    return Err(r(Refusal::DatumTwice(d.letter.clone())));
                }
            }
            round_features(&p.features, &records, &listed).map_err(r)?;
        }
        let in_sheets = shells.iter().enumerate().flat_map(|(body, (sheets, _))| sheets.iter().map(move |&face| PmiFace { body, face })).collect();
        out.push(Checked { pmi: part, nominals, in_sheets });
    }
    Ok(out)
}

/// What the PMI of a written product refers to.
pub(crate) struct Part<'a> {
    /// The product's `PRODUCT_DEFINITION_SHAPE`.
    pub(crate) shape: u64,
    /// The file's representation context and millimetre.
    pub(crate) context: u64,
    pub(crate) millimetre: u64,
    /// The written `ADVANCED_FACE` of each body's record faces.
    pub(crate) faces: &'a [Vec<u64>],
    /// The representations each body's solids and sheets are in.
    pub(crate) representations: &'a [(Option<u64>, Option<u64>)],
}

fn s(text: &str) -> Param {
    Param::Str(text.to_string())
}
fn r(id: u64) -> Param {
    Param::Ref(id)
}
fn refs(ids: &[u64]) -> Param {
    Param::List(ids.iter().map(|i| r(*i)).collect())
}
fn boolean(b: bool) -> Param {
    Param::Enum(if b { "T" } else { "F" }.into())
}
fn length(x: f64) -> Param {
    Param::Typed("LENGTH_MEASURE".into(), vec![Param::Real(x)])
}

fn modifier(m: Material) -> Param {
    Param::Enum(
        match m {
            Material::Maximum => "MAXIMUM_MATERIAL_REQUIREMENT",
            Material::Least => "LEAST_MATERIAL_REQUIREMENT",
        }
        .into(),
    )
}

fn letter(m: Material) -> &'static str {
    match m {
        Material::Maximum => "M",
        Material::Least => "L",
    }
}

struct Emitter<'w, 'a> {
    w: &'w mut Writer,
    part: &'a Part<'a>,
    in_sheets: &'a BTreeSet<PmiFace>,
    /// The aspect of each feature, by its sorted faces.
    aspects: BTreeMap<Vec<PmiFace>, u64>,
    /// The group of each pattern, by its features' sorted faces.
    groups: BTreeMap<Vec<Vec<PmiFace>>, u64>,
    /// The `DATUM` of each letter.
    datums: BTreeMap<String, u64>,
}

fn key(faces: &[PmiFace]) -> Vec<PmiFace> {
    let mut k = faces.to_vec();
    k.sort_unstable();
    k
}

impl Emitter<'_, '_> {
    /// Ties an aspect to each of its faces, in the representation the face is in.
    fn usages(&mut self, aspect: u64, faces: &[PmiFace]) {
        for p in key(faces) {
            let face = self.part.faces.get(p.body).and_then(|f| f.get(p.face)).copied().unwrap_or(0);
            let reps = self.part.representations.get(p.body).copied().unwrap_or((None, None));
            let rep = if self.in_sheets.contains(&p) { reps.1 } else { reps.0 }.or(reps.0).or(reps.1).unwrap_or(0);
            self.w.add_distinct("GEOMETRIC_ITEM_SPECIFIC_USAGE", &[s(""), s(""), r(aspect), r(rep), r(face)]);
        }
    }

    /// The one aspect of a feature.
    fn aspect(&mut self, faces: &[PmiFace]) -> u64 {
        let k = key(faces);
        if let Some(id) = self.aspects.get(&k) {
            return *id;
        }
        let id = self.w.add_distinct("SHAPE_ASPECT", &[s(""), s(""), r(self.part.shape), boolean(true)]);
        self.usages(id, faces);
        self.aspects.insert(k, id);
        id
    }

    /// The aspect a size or position applies to: the feature's own, or its pattern's group.
    fn target(&mut self, features: &[Vec<PmiFace>]) -> u64 {
        if let [one] = features {
            return self.aspect(one);
        }
        let mut members: Vec<Vec<PmiFace>> = features.iter().map(|f| key(f)).collect();
        members.sort();
        if let Some(id) = self.groups.get(&members) {
            return *id;
        }
        let group = self.w.add_distinct("COMPOSITE_GROUP_SHAPE_ASPECT", &[s(""), s("pattern of features"), r(self.part.shape), boolean(true)]);
        for f in features {
            let member = self.aspect(f);
            self.w.add_distinct("SHAPE_ASPECT_RELATIONSHIP", &[s(""), s(""), r(group), r(member)]);
        }
        self.groups.insert(members, group);
        group
    }

    fn measure(&mut self, x: f64) -> u64 {
        self.w.add_distinct("LENGTH_MEASURE_WITH_UNIT", &[length(x), r(self.part.millimetre)])
    }

    fn datum(&mut self, d: &PmiDatum) {
        let feature = self.w.add_distinct("DATUM_FEATURE", &[s(""), s(""), r(self.part.shape), boolean(true)]);
        self.usages(feature, &d.faces);
        self.aspects.insert(key(&d.faces), feature);
        let datum = self.w.add_distinct("DATUM", &[s(""), s(""), r(self.part.shape), boolean(false), s(&d.letter)]);
        self.w.add_distinct("SHAPE_ASPECT_RELATIONSHIP", &[s(""), s(""), r(feature), r(datum)]);
        self.w.add_distinct("ID_ATTRIBUTE", &[s(&d.name), r(feature)]);
        self.datums.insert(d.letter.clone(), datum);
    }

    fn size(&mut self, size: &PmiSize, nominal: f64) {
        let target = self.target(&size.features);
        let name = match size.kind {
            SizeKind::Diameter => "diameter",
            SizeKind::Radius => "radius",
        };
        let dimension = self.w.add_distinct("DIMENSIONAL_SIZE", &[r(target), s(name)]);
        let value = self.w.add_complex(&[
            ("LENGTH_MEASURE_WITH_UNIT", vec![]),
            ("MEASURE_REPRESENTATION_ITEM", vec![]),
            ("MEASURE_WITH_UNIT", vec![length(nominal), r(self.part.millimetre)]),
            ("REPRESENTATION_ITEM", vec![s("nominal value")]),
        ]);
        let mut items = vec![value];
        if size.limits == Some(Limits::Basic) {
            items.push(self.w.add_distinct("DESCRIPTIVE_REPRESENTATION_ITEM", &[s("dimensional note"), s("theoretical")]));
        }
        let rep = self.w.add_distinct("SHAPE_DIMENSION_REPRESENTATION", &[s(""), refs(&items), r(self.part.context)]);
        self.w.add_distinct("DIMENSIONAL_CHARACTERISTIC_REPRESENTATION", &[r(dimension), r(rep)]);
        let range = match &size.limits {
            None | Some(Limits::Basic) => None,
            Some(Limits::Deviations { lower_mm, upper_mm }) => {
                let lower = self.measure(*lower_mm);
                let upper = self.measure(*upper_mm);
                Some(self.w.add_distinct("TOLERANCE_VALUE", &[r(lower), r(upper)]))
            }
            Some(Limits::Fit { deviation, grade }) => {
                let zone = if deviation.bytes().all(|b| b.is_ascii_uppercase()) { "hole" } else { "shaft" };
                Some(self.w.add_distinct("LIMITS_AND_FITS", &[s(deviation), s(zone), s(grade), s("")]))
            }
        };
        if let Some(range) = range {
            self.w.add_distinct("PLUS_MINUS_TOLERANCE", &[r(range), r(dimension)]);
        }
        self.w.add_distinct("ID_ATTRIBUTE", &[s(&size.name), r(dimension)]);
    }

    /// The datum system of a reference frame (each compartment one datum).
    fn system(&mut self, datums: &[PmiDatumRef]) -> u64 {
        let mut compartments = Vec::new();
        for d in datums {
            let datum = self.datums.get(d.letter.as_str()).copied().unwrap_or(0);
            let modifiers = match d.material {
                None => Param::Null,
                Some(m) => Param::List(vec![Param::Typed("SIMPLE_DATUM_REFERENCE_MODIFIER".into(), vec![modifier(m)])]),
            };
            compartments.push(
                self.w.add_distinct("DATUM_REFERENCE_COMPARTMENT", &[s(""), Param::Null, r(self.part.shape), boolean(false), r(datum), modifiers]),
            );
        }
        let name: Vec<String> = datums
            .iter()
            .map(|d| match d.material {
                None => d.letter.clone(),
                Some(m) => format!("{}({})", d.letter, letter(m)),
            })
            .collect();
        self.w.add_distinct("DATUM_SYSTEM", &[s(&name.join("|")), s(""), r(self.part.shape), boolean(false), refs(&compartments)])
    }

    fn position(&mut self, p: &PmiPosition) {
        let target = self.target(&p.features);
        let magnitude = self.measure(p.value_mm);
        let base = vec![s(&p.name), s(""), r(magnitude), r(target)];
        let id = if p.datums.is_empty() && p.material.is_none() {
            self.w.add_distinct("POSITION_TOLERANCE", &base)
        } else {
            let mut records = vec![("GEOMETRIC_TOLERANCE", base)];
            if !p.datums.is_empty() {
                let system = self.system(&p.datums);
                records.push(("GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE", vec![refs(&[system])]));
            }
            if let Some(m) = p.material {
                records.push(("GEOMETRIC_TOLERANCE_WITH_MODIFIERS", vec![Param::List(vec![modifier(m)])]));
            }
            records.push(("POSITION_TOLERANCE", vec![]));
            self.w.add_complex(&records)
        };
        if p.diameter_zone {
            let form = self.w.add_distinct("TOLERANCE_ZONE_FORM", &[s("cylindrical or circular")]);
            self.w.add_distinct("TOLERANCE_ZONE", &[s(""), s(""), r(self.part.shape), boolean(false), refs(&[id]), r(form)]);
        }
    }
}

#[cfg(test)]
mod tests;

/// Writes a checked part's PMI: datums first, then sizes, then positions.
pub(crate) fn emit(w: &mut Writer, part: &Part<'_>, checked: &Checked<'_>) {
    let mut e = Emitter { w, part, in_sheets: &checked.in_sheets, aspects: BTreeMap::new(), groups: BTreeMap::new(), datums: BTreeMap::new() };
    for d in &checked.pmi.datums {
        e.datum(d);
    }
    for (size, nominal) in checked.pmi.sizes.iter().zip(&checked.nominals) {
        e.size(size, *nominal);
    }
    for p in &checked.pmi.positions {
        e.position(p);
    }
}
