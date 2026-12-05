//! The semantic manufacturing information (PMI) of a STEP AP242 file as plain data, read from a
//! parsed [`Exchange`]: datum features, the sizes of round features (a diameter or a radius) and
//! position tolerances, in the entity forms of the CAx-IF recommended practices for the
//! representation of PMI in AP242. Nothing else is read as PMI: every other dimension, tolerance,
//! datum target or common datum the file states is listed in [`Pmi::left_out`], each with the
//! reason, and so is an item of the three kinds this reader cannot take whole (a projected zone,
//! a modifier it does not know, a datum set up by targets). Graphic PMI (the drawn callouts) and
//! saved views are not read and not listed.
//!
//! Each item names the faces it is attached to by their entity ids (`ADVANCED_FACE` or
//! `FACE_SURFACE`), through the `GEOMETRIC_ITEM_SPECIFIC_USAGE` and
//! `ITEM_IDENTIFIED_REPRESENTATION_USAGE` entities of its shape aspect; a pattern of features is a
//! `COMPOSITE_GROUP_SHAPE_ASPECT` whose members each have faces. The topology itself is read
//! elsewhere: that a face belongs to the item's part, and that a size's faces are round and
//! agree with the size, is checked by whoever builds the bodies, against them.
//!
//! The values are the ones the file states, in millimetres: each number times the factor of its
//! own unit ([`units::unit_factor`]), the only arithmetic here. A writer measures what it writes
//! from the solid; a reader keeps what the file says.
//!
//! Input is hostile: every reference followed must exist and be of the expected kind, an
//! item names at most [`MAX_FACES`] faces, a pattern is one level deep, a file holds at most
//! [`MAX_ITEMS`] PMI entities, nothing is pre-allocated from a count in the file, and every
//! refusal is a typed [`Reason`], never a panic.
//!
//! Origin: the semantic PMI reader of Catallax's `crates/catallax-import/src/pmi.rs` (MIT, by
//! Pedro De Paiva), cut down to datums, sizes and position tolerances and written on this
//! crate's exchange structure and units.

use std::collections::{BTreeMap, BTreeSet};

use super::p21::{Entity, Exchange, Param};
use super::read::MAX_COORD;
use super::units::{self, UnitKind};

/// Most PMI entities (datums, dimensions, tolerances, read or left out) one file may hold.
pub const MAX_ITEMS: usize = 100_000;
/// Most faces one item may name, over all its features.
pub const MAX_FACES: usize = 100_000;

/// The semantic PMI of a file. Every vector is in entity id order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pmi {
    /// Every datum read.
    pub datums: Vec<Datum>,
    /// Every diameter and radius read.
    pub sizes: Vec<Size>,
    /// Every position tolerance read.
    pub positions: Vec<Position>,
    /// Every PMI entity not read, and why.
    pub left_out: Vec<LeftOut>,
}

/// `DATUM`: a datum letter and the faces of the one `DATUM_FEATURE` that establishes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Datum {
    /// The `DATUM` entity id.
    pub entity: u64,
    /// The `DATUM_FEATURE` entity id.
    pub feature: u64,
    /// The datum feature's `ID_ATTRIBUTE` (empty when it has none).
    pub name: String,
    /// The identification letter, such as `A`.
    pub letter: String,
    /// The faces (entity ids), in the order the file lists them, each once.
    pub faces: Vec<u64>,
}

/// Which size of a round feature a `DIMENSIONAL_SIZE` gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeKind {
    /// `'diameter'`.
    Diameter,
    /// `'radius'`.
    Radius,
}

/// The limits of a size.
#[derive(Clone, Debug, PartialEq)]
pub enum Limits {
    /// `TOLERANCE_VALUE`: deviations from the nominal, in millimetres, as the file states them.
    Deviations {
        /// The lower deviation.
        lower_mm: f64,
        /// The upper deviation.
        upper_mm: f64,
    },
    /// `LIMITS_AND_FITS`: an ISO 286 tolerance class, such as `H` and `7`.
    Fit {
        /// The fundamental deviation: capital letters for a hole, small letters for a shaft.
        deviation: String,
        /// The tolerance grade, such as `7`.
        grade: String,
    },
    /// The size is basic (theoretically exact): a `'theoretical'` note and no limits.
    Basic,
}

/// `DIMENSIONAL_SIZE`: the diameter or radius of one round feature, or of every feature of a
/// pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    /// The `DIMENSIONAL_SIZE` entity id.
    pub entity: u64,
    /// Its `ID_ATTRIBUTE` (empty when it has none).
    pub name: String,
    /// Diameter or radius.
    pub kind: SizeKind,
    /// The features it applies to, each a list of faces (entity ids). Several are a pattern.
    pub features: Vec<Vec<u64>>,
    /// The nominal value the file states, in millimetres.
    pub nominal_mm: f64,
    /// The limits, or `None` for a size under the part's general tolerance.
    pub limits: Option<Limits>,
}

/// The material condition a tolerance or a datum reference applies at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// Maximum material (requirement or condition).
    Maximum,
    /// Least material (requirement or condition).
    Least,
}

/// One compartment of a tolerance's datum reference frame.
#[derive(Clone, Debug, PartialEq)]
pub struct DatumReference {
    /// The `DATUM` entity id.
    pub datum: u64,
    /// Its letter.
    pub letter: String,
    /// A material boundary modifier on the reference, if it has one.
    pub material: Option<Material>,
}

/// `POSITION_TOLERANCE`, plain or with datums and a material modifier.
#[derive(Clone, Debug, PartialEq)]
pub struct Position {
    /// The tolerance's entity id.
    pub entity: u64,
    /// Its name, or its `ID_ATTRIBUTE` when the name is empty (empty when it has neither).
    pub name: String,
    /// The width of the tolerance zone, in millimetres.
    pub value_mm: f64,
    /// The zone is a cylinder (or a circle) and the value its diameter.
    pub diameter_zone: bool,
    /// The material condition the tolerance applies at, if stated.
    pub material: Option<Material>,
    /// The datum references, primary first (at most three).
    pub datums: Vec<DatumReference>,
    /// The features it applies to, each a list of faces (entity ids). Several are a pattern.
    pub features: Vec<Vec<u64>>,
}

/// A PMI entity that was not read.
#[derive(Clone, Debug, PartialEq)]
pub struct LeftOut {
    /// Its entity id.
    pub entity: u64,
    /// Its entity type (the first record's, for a complex instance).
    pub kind: String,
    /// Why it was not read.
    pub reason: Reason,
}

/// Why a PMI entity was not read.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Reason {
    /// A kind of PMI this reader does not read.
    #[error("{0} is not read: only datums, diameters, radii and position tolerances are")]
    NotRead(String),
    /// An entity it follows is not in the file.
    #[error("#{0} is missing")]
    Missing(u64),
    /// An entity it follows does not have the attributes its type has.
    #[error("#{entity}: {what}")]
    Malformed {
        /// The entity.
        entity: u64,
        /// What is wrong with it.
        what: &'static str,
    },
    /// It is attached to a kind of shape aspect that is not read.
    #[error("it is attached to #{entity}, a {kind}, which is not read")]
    Aspect {
        /// The shape aspect.
        entity: u64,
        /// Its type.
        kind: String,
    },
    /// Its shape aspect names no face, and has no pattern members that do.
    #[error("shape aspect #{0} is attached to no face")]
    NoFace(u64),
    /// Its shape aspect is attached to something that is not a face.
    #[error("it is attached to #{entity}, a {kind}, not to a face")]
    NotAFace {
        /// The item.
        entity: u64,
        /// Its type.
        kind: String,
    },
    /// It names more than [`MAX_FACES`] faces.
    #[error("it names more than {MAX_FACES} faces")]
    TooManyFaces,
    /// A member of its pattern is itself a pattern.
    #[error("pattern member #{0} is a pattern itself")]
    NestedPattern(u64),
    /// A datum with no identification letter.
    #[error("the datum has no letter")]
    NoLetter,
    /// A datum set up by datum targets.
    #[error("the datum is set up by datum targets")]
    Targets,
    /// A datum without exactly one datum feature.
    #[error("the datum has {0} datum features, not one")]
    DatumFeatures(usize),
    /// A datum feature on each feature of a pattern.
    #[error("the datum feature is on each feature of a pattern")]
    DatumOnPattern,
    /// A value that is not a length measure.
    #[error("#{0} is not a length")]
    NotALength(u64),
    /// A length whose unit is not a length unit, or cannot be read.
    #[error("#{0} is not a length unit")]
    Unit(u64),
    /// A length that is not a finite number below the largest coordinate read.
    #[error("#{0} states a length out of range")]
    OutOfRange(u64),
    /// A size with no nominal value, or more than one.
    #[error("it states {0} nominal values, not one")]
    Nominals(usize),
    /// A size given as an upper and a lower limit value.
    #[error("it is given as limit values, which are not read")]
    LimitValues,
    /// A value with a maximum, minimum or average qualifier.
    #[error("its value has a type qualifier")]
    Qualifier,
    /// A dimension note other than `theoretical` (such as `auxiliary`).
    #[error("it carries the note '{0}'")]
    Note(String),
    /// A dimension with modifiers (a compound representation item).
    #[error("it has dimension modifiers")]
    Modifiers,
    /// Limits of a kind not read.
    #[error("its limits are a {0}")]
    LimitKind(String),
    /// More than one set of limits.
    #[error("it has {0} sets of limits")]
    LimitSets(usize),
    /// A basic size that also has limits.
    #[error("it is basic and has limits")]
    BasicWithLimits,
    /// A geometric tolerance that is also another kind.
    #[error("it is also a {0}")]
    AlsoA(String),
    /// A modifier not read.
    #[error("it has the modifier {0}")]
    Modifier(String),
    /// A material modifier stated more than once.
    #[error("its material modifier is stated more than once")]
    TwoMaterials,
    /// A tolerance on the whole part, not on a feature.
    #[error("it applies to the whole part")]
    WholePart,
    /// A datum reference that is not a single datum (a common datum, a datum system of
    /// several systems, …).
    #[error("datum reference #{0} is not one datum")]
    NotOneDatum(u64),
    /// More than three datum references, or none in a datum system.
    #[error("it has {0} datum references, not one to three")]
    DatumCount(usize),
    /// A datum referred to twice.
    #[error("datum {0} is referred to twice")]
    RepeatedDatum(String),
    /// Ranked datum references whose precedences are not 1, 2, 3.
    #[error("its datum precedences are not 1, 2, 3")]
    Precedence,
    /// A tolerance zone this reader does not take.
    #[error("its tolerance zone is {0}")]
    Zone(String),
    /// More than one tolerance zone.
    #[error("it has {0} tolerance zones")]
    Zones(usize),
}

/// Why a file's PMI was not read at all.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// More PMI entities than [`MAX_ITEMS`].
    #[error("the file has more than {MAX_ITEMS} PMI entities")]
    TooManyItems,
}

type Res<T> = Result<T, Reason>;

/// Every geometric tolerance type but position: each is left out.
const OTHER_TOLERANCES: [&str; 14] = [
    "ANGULARITY_TOLERANCE",
    "CIRCULAR_RUNOUT_TOLERANCE",
    "COAXIALITY_TOLERANCE",
    "CONCENTRICITY_TOLERANCE",
    "CYLINDRICITY_TOLERANCE",
    "FLATNESS_TOLERANCE",
    "LINE_PROFILE_TOLERANCE",
    "PARALLELISM_TOLERANCE",
    "PERPENDICULARITY_TOLERANCE",
    "ROUNDNESS_TOLERANCE",
    "STRAIGHTNESS_TOLERANCE",
    "SURFACE_PROFILE_TOLERANCE",
    "SYMMETRY_TOLERANCE",
    "TOTAL_RUNOUT_TOLERANCE",
];

/// The other semantic PMI entities: each is left out.
const OTHER_PMI: [&str; 9] = [
    "ANGULAR_LOCATION",
    "ANGULAR_SIZE",
    "COMMON_DATUM",
    "DATUM_TARGET",
    "DIMENSIONAL_LOCATION",
    "DIMENSIONAL_LOCATION_WITH_PATH",
    "DIMENSIONAL_SIZE_WITH_PATH",
    "PLACED_DATUM_TARGET_FEATURE",
    "SURFACE_TEXTURE_REPRESENTATION",
];

/// The records a position tolerance may have.
const POSITION_RECORDS: [&str; 5] = [
    "GEOMETRIC_TOLERANCE",
    "GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE",
    "GEOMETRIC_TOLERANCE_WITH_MODIFIERS",
    "MODIFIED_GEOMETRIC_TOLERANCE",
    "POSITION_TOLERANCE",
];

/// The shape aspects items are read on.
const ASPECTS: [&str; 5] = [
    "COMPOSITE_GROUP_SHAPE_ASPECT",
    "COMPOSITE_SHAPE_ASPECT",
    "COMPOSITE_UNIT_SHAPE_ASPECT",
    "DATUM_FEATURE",
    "SHAPE_ASPECT",
];

/// What one PMI entity is.
enum Candidate {
    Datum,
    Size,
    Position,
    Other,
}

fn candidate(e: &Entity) -> Option<Candidate> {
    if e.records.iter().any(|r| {
        OTHER_PMI.contains(&r.name.as_str()) || OTHER_TOLERANCES.contains(&r.name.as_str())
    }) {
        return Some(Candidate::Other);
    }
    if e.has("POSITION_TOLERANCE") {
        return Some(Candidate::Position);
    }
    match e.name() {
        "DATUM" => Some(if e.is_complex() {
            Candidate::Other
        } else {
            Candidate::Datum
        }),
        "DIMENSIONAL_SIZE" => Some(if e.is_complex() {
            Candidate::Other
        } else {
            Candidate::Size
        }),
        _ if e.has("DATUM") || e.has("DIMENSIONAL_SIZE") => Some(Candidate::Other),
        _ => None,
    }
}

fn string(p: Option<&Param>) -> String {
    p.and_then(Param::as_str).unwrap_or("").to_string()
}

fn reference(p: Option<&Param>, entity: u64, what: &'static str) -> Res<u64> {
    p.and_then(Param::as_ref_id)
        .ok_or(Reason::Malformed { entity, what })
}

/// The entities that refer to each entity through one attribute, built in one pass.
#[derive(Default)]
struct Index {
    /// Shape aspect → its face usages.
    usages: BTreeMap<u64, Vec<u64>>,
    /// Relating aspect → (relationship, related aspect).
    related: BTreeMap<u64, Vec<(u64, u64)>>,
    /// Related aspect → (relationship, relating aspect).
    relating: BTreeMap<u64, Vec<(u64, u64)>>,
    /// Dimension → its `DIMENSIONAL_CHARACTERISTIC_REPRESENTATION`s.
    characteristics: BTreeMap<u64, Vec<u64>>,
    /// Dimension → its `PLUS_MINUS_TOLERANCE`s.
    plus_minus: BTreeMap<u64, Vec<u64>>,
    /// Tolerance → the tolerance zones it defines.
    zones: BTreeMap<u64, Vec<u64>>,
    /// Tolerance zone → the zone definitions (projected and others) of it.
    zone_definitions: BTreeMap<u64, Vec<u64>>,
    /// Item → the values of its `ID_ATTRIBUTE`s.
    ids: BTreeMap<u64, Vec<String>>,
}

impl Index {
    fn new(ex: &Exchange) -> Self {
        let mut ix = Index::default();
        let push = |m: &mut BTreeMap<u64, Vec<u64>>, key: Option<u64>, value: u64| {
            if let Some(k) = key {
                m.entry(k).or_default().push(value);
            }
        };
        for (&id, e) in &ex.entities {
            for kind in [
                "GEOMETRIC_ITEM_SPECIFIC_USAGE",
                "ITEM_IDENTIFIED_REPRESENTATION_USAGE",
            ] {
                if let Some(p) = e.record(kind) {
                    push(&mut ix.usages, p.get(2).and_then(Param::as_ref_id), id);
                }
            }
            let p = e.params();
            match e.name() {
                "SHAPE_ASPECT_RELATIONSHIP" if !e.is_complex() => {
                    if let (Some(a), Some(b)) = (
                        p.get(2).and_then(Param::as_ref_id),
                        p.get(3).and_then(Param::as_ref_id),
                    ) {
                        ix.related.entry(a).or_default().push((id, b));
                        ix.relating.entry(b).or_default().push((id, a));
                    }
                }
                "DIMENSIONAL_CHARACTERISTIC_REPRESENTATION" => push(
                    &mut ix.characteristics,
                    p.first().and_then(Param::as_ref_id),
                    id,
                ),
                "PLUS_MINUS_TOLERANCE" => {
                    push(&mut ix.plus_minus, p.get(1).and_then(Param::as_ref_id), id);
                }
                "ID_ATTRIBUTE" => {
                    if let Some(item) = p.get(1).and_then(Param::as_ref_id) {
                        ix.ids.entry(item).or_default().push(string(p.first()));
                    }
                }
                _ => {}
            }
            if let Some(z) = e.record("TOLERANCE_ZONE") {
                // A simple zone lists its defining tolerances fifth; so does the record of a
                // complex one.
                for t in z
                    .get(4)
                    .and_then(Param::as_list)
                    .into_iter()
                    .flatten()
                    .filter_map(Param::as_ref_id)
                {
                    ix.zones.entry(t).or_default().push(id);
                }
            }
            if e.records
                .iter()
                .any(|r| r.name.ends_with("ZONE_DEFINITION"))
            {
                let zone = e
                    .records
                    .iter()
                    .find(|r| r.name.ends_with("ZONE_DEFINITION"))
                    .and_then(|r| r.params.first())
                    .and_then(Param::as_ref_id);
                push(&mut ix.zone_definitions, zone, id);
            }
        }
        ix
    }

    /// The first non-empty `ID_ATTRIBUTE` of an item.
    fn id(&self, item: u64) -> String {
        self.ids
            .get(&item)
            .into_iter()
            .flatten()
            .find(|s| !s.is_empty())
            .cloned()
            .unwrap_or_default()
    }
}

struct Reader<'a> {
    ex: &'a Exchange,
    ix: Index,
}

impl Reader<'_> {
    fn entity(&self, id: u64) -> Res<&Entity> {
        self.ex.get(id).ok_or(Reason::Missing(id))
    }

    /// The type a shape aspect is read as, or why it is not.
    fn aspect(&self, id: u64) -> Res<&Entity> {
        let e = self.entity(id)?;
        if e.records.iter().all(|r| ASPECTS.contains(&r.name.as_str())) {
            Ok(e)
        } else {
            Err(Reason::Aspect {
                entity: id,
                kind: e.name().to_string(),
            })
        }
    }

    /// The faces the usages of `aspect` name, in file order, each once, added to `seen`.
    fn faces_of(&self, aspect: u64, seen: &mut BTreeSet<u64>) -> Res<Vec<u64>> {
        let (mut faces, mut own) = (Vec::new(), BTreeSet::new());
        for &usage in self.ix.usages.get(&aspect).into_iter().flatten() {
            let e = self.entity(usage)?;
            let p = e
                .record("GEOMETRIC_ITEM_SPECIFIC_USAGE")
                .or_else(|| e.record("ITEM_IDENTIFIED_REPRESENTATION_USAGE"))
                .ok_or(Reason::Malformed {
                    entity: usage,
                    what: "expected a face usage",
                })?;
            let items: Vec<u64> = match p.get(4) {
                Some(Param::Ref(id)) => vec![*id],
                Some(Param::Typed(select, v)) if select == "SET_REPRESENTATION_ITEM" => v
                    .first()
                    .and_then(Param::as_list)
                    .into_iter()
                    .flatten()
                    .filter_map(Param::as_ref_id)
                    .collect(),
                Some(Param::List(v)) => v.iter().filter_map(Param::as_ref_id).collect(),
                _ => {
                    return Err(Reason::Malformed {
                        entity: usage,
                        what: "expected the faces it identifies",
                    });
                }
            };
            for item in items {
                let kind = self.entity(item)?.name();
                if kind != "ADVANCED_FACE" && kind != "FACE_SURFACE" {
                    return Err(Reason::NotAFace {
                        entity: item,
                        kind: kind.to_string(),
                    });
                }
                if seen.len() >= MAX_FACES && !seen.contains(&item) {
                    return Err(Reason::TooManyFaces);
                }
                seen.insert(item);
                if own.insert(item) {
                    faces.push(item);
                }
            }
        }
        Ok(faces)
    }

    /// The features an aspect stands for: its own faces, or one feature per member of its
    /// pattern (one feature of all of them for `'multiple elements'`).
    fn features(&self, aspect: u64) -> Res<Vec<Vec<u64>>> {
        let e = self.aspect(aspect)?;
        let mut seen = BTreeSet::new();
        let own = self.faces_of(aspect, &mut seen)?;
        if !own.is_empty() {
            return Ok(vec![own]);
        }
        let mut features = Vec::new();
        for &(_, member) in self.ix.related.get(&aspect).into_iter().flatten() {
            let m = self.entity(member)?;
            if m.name() == "DATUM" || m.has("DATUM") {
                continue;
            }
            self.aspect(member)?;
            let faces = self.faces_of(member, &mut seen)?;
            if faces.is_empty() {
                return Err(if self.ix.related.contains_key(&member) {
                    Reason::NestedPattern(member)
                } else {
                    Reason::NoFace(member)
                });
            }
            features.push(faces);
        }
        if features.is_empty() {
            return Err(Reason::NoFace(aspect));
        }
        let p = e.record("SHAPE_ASPECT").unwrap_or_else(|| e.params());
        if [p.first(), p.get(1)]
            .into_iter()
            .any(|t| t.and_then(Param::as_str) == Some("multiple elements"))
        {
            let mut kept = BTreeSet::new();
            let one = features
                .into_iter()
                .flatten()
                .filter(|f| kept.insert(*f))
                .collect();
            return Ok(vec![one]);
        }
        Ok(features)
    }

    /// A length measure in millimetres, with the name it carries as a representation item.
    fn length(&self, id: u64) -> Res<(String, f64)> {
        let e = self.entity(id)?;
        let (name, value, unit) = if let Some(m) = e.record("MEASURE_WITH_UNIT") {
            (
                string(e.record("REPRESENTATION_ITEM").and_then(<[Param]>::first)),
                m.first(),
                m.get(1),
            )
        } else {
            let p = e.params();
            match e.name() {
                "MEASURE_REPRESENTATION_ITEM" => (string(p.first()), p.get(1), p.get(2)),
                "LENGTH_MEASURE_WITH_UNIT"
                | "POSITIVE_LENGTH_MEASURE_WITH_UNIT"
                | "NON_NEGATIVE_LENGTH_MEASURE_WITH_UNIT" => (String::new(), p.first(), p.get(1)),
                _ => return Err(Reason::NotALength(id)),
            }
        };
        let value = match value {
            Some(Param::Typed(t, _)) if !t.ends_with("LENGTH_MEASURE") => {
                return Err(Reason::NotALength(id));
            }
            Some(v) => v.as_f64().ok_or(Reason::NotALength(id))?,
            None => return Err(Reason::NotALength(id)),
        };
        let unit = reference(unit, id, "expected a unit")?;
        let Some((UnitKind::Length, factor)) = units::unit_factor(self.ex, unit) else {
            return Err(Reason::Unit(unit));
        };
        let mm = value * factor;
        if mm.is_nan() || mm.abs() >= MAX_COORD {
            return Err(Reason::OutOfRange(id));
        }
        Ok((name, mm))
    }

    fn datum(&self, id: u64) -> Res<Datum> {
        let letter = string(self.entity(id)?.params().get(4));
        if letter.is_empty() {
            return Err(Reason::NoLetter);
        }
        let mut features = Vec::new();
        for &(_, relating) in self.ix.relating.get(&id).into_iter().flatten() {
            let e = self.entity(relating)?;
            if e.has("DATUM_TARGET") || e.has("PLACED_DATUM_TARGET_FEATURE") {
                return Err(Reason::Targets);
            }
            if e.has("DATUM_FEATURE") {
                features.push(relating);
            }
        }
        let [feature] = features.as_slice() else {
            return Err(Reason::DatumFeatures(features.len()));
        };
        let members = self.features(*feature)?;
        if members.len() > 1 {
            return Err(Reason::DatumOnPattern);
        }
        Ok(Datum {
            entity: id,
            feature: *feature,
            name: self.ix.id(*feature),
            letter,
            faces: members.into_iter().flatten().collect(),
        })
    }

    fn size(&self, id: u64) -> Res<Size> {
        let p = self.entity(id)?.params();
        let kind = match p.get(1).and_then(Param::as_str) {
            Some("diameter") => SizeKind::Diameter,
            Some("radius") => SizeKind::Radius,
            Some(other) => return Err(Reason::NotRead(format!("a '{other}' DIMENSIONAL_SIZE"))),
            None => {
                return Err(Reason::Malformed {
                    entity: id,
                    what: "expected the name of the size",
                });
            }
        };
        let aspect = reference(p.first(), id, "expected the feature it applies to")?;
        let (mut nominals, mut basic) = (Vec::new(), false);
        for &dcr in self.ix.characteristics.get(&id).into_iter().flatten() {
            let rep = reference(
                self.entity(dcr)?.params().get(1),
                dcr,
                "expected a representation",
            )?;
            let items = self
                .entity(rep)?
                .params()
                .get(1)
                .and_then(Param::as_list)
                .ok_or(Reason::Malformed {
                    entity: rep,
                    what: "expected its items",
                })?;
            for item in items.iter().filter_map(Param::as_ref_id) {
                let e = self.entity(item)?;
                if let Some(q) = e.record("QUALIFIED_REPRESENTATION_ITEM") {
                    for qualifier in q
                        .first()
                        .and_then(Param::as_list)
                        .into_iter()
                        .flatten()
                        .filter_map(Param::as_ref_id)
                    {
                        if self.entity(qualifier)?.has("TYPE_QUALIFIER") {
                            return Err(Reason::Qualifier);
                        }
                    }
                }
                match e.name() {
                    "DESCRIPTIVE_REPRESENTATION_ITEM" => {
                        match e.params().get(1).and_then(Param::as_str) {
                            Some("theoretical") => basic = true,
                            note => return Err(Reason::Note(note.unwrap_or("").to_string())),
                        }
                    }
                    "COMPOUND_REPRESENTATION_ITEM" => return Err(Reason::Modifiers),
                    _ => match self.length(item) {
                        Ok((name, _)) if name.contains("upper") || name.contains("lower") => {
                            return Err(Reason::LimitValues);
                        }
                        Ok((_, mm)) => nominals.push((item, mm)),
                        Err(Reason::NotALength(_)) => {}
                        Err(e) => return Err(e),
                    },
                }
            }
        }
        let [(item, nominal_mm)] = nominals.as_slice() else {
            return Err(Reason::Nominals(nominals.len()));
        };
        if nominal_mm.is_nan() || *nominal_mm <= 0.0 {
            return Err(Reason::Malformed {
                entity: *item,
                what: "expected a size above zero",
            });
        }
        let sets = self.ix.plus_minus.get(&id).map_or(&[][..], Vec::as_slice);
        let limits = match sets {
            [] => None,
            [pm] => Some(self.limits(*pm)?),
            _ => return Err(Reason::LimitSets(sets.len())),
        };
        let limits = match (basic, limits) {
            (true, Some(_)) => return Err(Reason::BasicWithLimits),
            (true, None) => Some(Limits::Basic),
            (false, l) => l,
        };
        Ok(Size {
            entity: id,
            name: self.ix.id(id),
            kind,
            features: self.features(aspect)?,
            nominal_mm: *nominal_mm,
            limits,
        })
    }

    /// The range of a `PLUS_MINUS_TOLERANCE`.
    fn limits(&self, pm: u64) -> Res<Limits> {
        let range = reference(self.entity(pm)?.params().first(), pm, "expected its range")?;
        let e = self.entity(range)?;
        let p = e.params();
        match e.name() {
            "TOLERANCE_VALUE" => Ok(Limits::Deviations {
                lower_mm: self
                    .length(reference(p.first(), range, "expected a lower bound")?)?
                    .1,
                upper_mm: self
                    .length(reference(p.get(1), range, "expected an upper bound")?)?
                    .1,
            }),
            "LIMITS_AND_FITS" => {
                // Written as `'H'` and `'7'`, or whole as `'H7'` in either field.
                let class = format!("{}{}", string(p.first()).trim(), string(p.get(2)).trim());
                let split = class
                    .find(|c: char| c.is_ascii_digit())
                    .unwrap_or(class.len());
                let (deviation, grade) = class
                    .split_at_checked(split)
                    .unwrap_or((class.as_str(), ""));
                Ok(Limits::Fit {
                    deviation: deviation.to_string(),
                    grade: grade.to_string(),
                })
            }
            other => Err(Reason::LimitKind(other.to_string())),
        }
    }

    /// A datum reference's datum: a simple `DATUM` with a letter.
    fn referenced_datum(&self, id: u64) -> Res<(u64, String)> {
        let e = self.entity(id)?;
        if e.is_complex() || e.name() != "DATUM" {
            return Err(Reason::NotOneDatum(id));
        }
        let letter = string(e.params().get(4));
        if letter.is_empty() {
            return Err(Reason::NoLetter);
        }
        Ok((id, letter))
    }

    /// A material modifier.
    fn material(name: &str) -> Res<Option<Material>> {
        match name {
            "MAXIMUM_MATERIAL_REQUIREMENT" | "MAXIMUM_MATERIAL_CONDITION" => {
                Ok(Some(Material::Maximum))
            }
            "LEAST_MATERIAL_REQUIREMENT" | "LEAST_MATERIAL_CONDITION" => Ok(Some(Material::Least)),
            "REGARDLESS_OF_FEATURE_SIZE" => Ok(None),
            other => Err(Reason::Modifier(other.to_string())),
        }
    }

    /// The datum references of a tolerance: one `DATUM_SYSTEM` of compartments, or ranked
    /// `DATUM_REFERENCE`s.
    fn datum_references(&self, systems: &[Param]) -> Res<Vec<DatumReference>> {
        let ids: Vec<u64> = systems.iter().filter_map(Param::as_ref_id).collect();
        let mut out = Vec::new();
        if let [system] = ids.as_slice()
            && self.entity(*system)?.name() == "DATUM_SYSTEM"
        {
            let e = self.entity(*system)?;
            if e.is_complex() {
                return Err(Reason::NotOneDatum(*system));
            }
            let compartments =
                e.params()
                    .get(4)
                    .and_then(Param::as_list)
                    .ok_or(Reason::Malformed {
                        entity: *system,
                        what: "expected its compartments",
                    })?;
            if compartments.is_empty() || compartments.len() > 3 {
                return Err(Reason::DatumCount(compartments.len()));
            }
            for c in compartments {
                let c = c.as_ref_id().ok_or(Reason::Malformed {
                    entity: *system,
                    what: "expected a compartment",
                })?;
                let ce = self.entity(c)?;
                if ce.is_complex() || ce.name() != "DATUM_REFERENCE_COMPARTMENT" {
                    return Err(Reason::NotOneDatum(c));
                }
                let cp = ce.params();
                let (datum, letter) =
                    self.referenced_datum(reference(cp.get(4), c, "expected its datum")?)?;
                let mut material = None;
                match cp.get(5) {
                    None | Some(Param::Null | Param::Derived) => {}
                    Some(Param::List(mods)) => {
                        for m in mods {
                            let name = match m {
                                Param::Typed(t, v) if t == "SIMPLE_DATUM_REFERENCE_MODIFIER" => {
                                    v.first().and_then(Param::as_enum)
                                }
                                Param::Enum(e) => Some(e.as_str()),
                                _ => None,
                            }
                            .ok_or(Reason::Malformed {
                                entity: c,
                                what: "expected a datum reference modifier",
                            })?;
                            if let Some(found) = Self::material(name)?
                                && material.replace(found).is_some()
                            {
                                return Err(Reason::TwoMaterials);
                            }
                        }
                    }
                    Some(_) => {
                        return Err(Reason::Malformed {
                            entity: c,
                            what: "expected its modifiers",
                        });
                    }
                }
                out.push(DatumReference {
                    datum,
                    letter,
                    material,
                });
            }
        } else {
            let mut ranked = Vec::new();
            for &r in &ids {
                let e = self.entity(r)?;
                if e.is_complex() || e.name() != "DATUM_REFERENCE" {
                    return Err(Reason::NotOneDatum(r));
                }
                let rank = e
                    .params()
                    .first()
                    .and_then(Param::as_i64)
                    .ok_or(Reason::Malformed {
                        entity: r,
                        what: "expected a precedence",
                    })?;
                let (datum, letter) =
                    self.referenced_datum(reference(e.params().get(1), r, "expected its datum")?)?;
                ranked.push((
                    rank,
                    DatumReference {
                        datum,
                        letter,
                        material: None,
                    },
                ));
            }
            if ranked.len() > 3 {
                return Err(Reason::DatumCount(ranked.len()));
            }
            ranked.sort_by_key(|(rank, _)| *rank);
            if ranked
                .iter()
                .zip(1..)
                .any(|((rank, _), want)| *rank != want)
            {
                return Err(Reason::Precedence);
            }
            out = ranked.into_iter().map(|(_, d)| d).collect();
        }
        for (i, d) in out.iter().enumerate() {
            if out
                .get(..i)
                .unwrap_or_default()
                .iter()
                .any(|o| o.letter == d.letter)
            {
                return Err(Reason::RepeatedDatum(d.letter.clone()));
            }
        }
        Ok(out)
    }

    fn position(&self, id: u64) -> Res<Position> {
        let e = self.entity(id)?;
        let mut seen = BTreeSet::new();
        for r in &e.records {
            if !POSITION_RECORDS.contains(&r.name.as_str()) {
                return Err(Reason::AlsoA(r.name.clone()));
            }
            if !seen.insert(r.name.as_str()) {
                return Err(Reason::Malformed {
                    entity: id,
                    what: "a record is stated twice",
                });
            }
        }
        let base = if e.is_complex() {
            if e.record("POSITION_TOLERANCE")
                .is_some_and(|p| !p.is_empty())
            {
                return Err(Reason::Malformed {
                    entity: id,
                    what: "expected POSITION_TOLERANCE to have no attributes of its own",
                });
            }
            e.record("GEOMETRIC_TOLERANCE").ok_or(Reason::Malformed {
                entity: id,
                what: "expected its tolerance values",
            })?
        } else {
            e.params()
        };
        if base.len() != 4 {
            return Err(Reason::Malformed {
                entity: id,
                what: "expected four tolerance attributes",
            });
        }
        let mut material = None;
        for record in [
            "GEOMETRIC_TOLERANCE_WITH_MODIFIERS",
            "MODIFIED_GEOMETRIC_TOLERANCE",
        ] {
            let Some(p) = e.record(record) else { continue };
            let mods: Vec<&str> = match p.first() {
                Some(Param::List(v)) => v
                    .iter()
                    .map(|m| {
                        m.as_enum().ok_or(Reason::Malformed {
                            entity: id,
                            what: "expected a modifier",
                        })
                    })
                    .collect::<Res<_>>()?,
                Some(Param::Enum(m)) => vec![m.as_str()],
                _ => {
                    return Err(Reason::Malformed {
                        entity: id,
                        what: "expected its modifiers",
                    });
                }
            };
            for m in mods {
                if let Some(found) = Self::material(m)?
                    && material.replace(found).is_some()
                {
                    return Err(Reason::TwoMaterials);
                }
            }
        }
        let magnitude = reference(base.get(2), id, "expected its magnitude")?;
        let (_, value_mm) = self.length(magnitude)?;
        if value_mm.is_nan() || value_mm < 0.0 {
            return Err(Reason::Malformed {
                entity: magnitude,
                what: "expected a tolerance of zero or more",
            });
        }
        let target = reference(base.get(3), id, "expected the feature it applies to")?;
        let te = self.entity(target)?;
        let aspect = match te.name() {
            "DIMENSIONAL_SIZE" => reference(
                te.params().first(),
                target,
                "expected the feature it applies to",
            )?,
            "PRODUCT_DEFINITION_SHAPE" => return Err(Reason::WholePart),
            _ => target,
        };
        let datums = match e.record("GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE") {
            Some(p) => {
                let list = p
                    .first()
                    .and_then(Param::as_list)
                    .ok_or(Reason::Malformed {
                        entity: id,
                        what: "expected its datum systems",
                    })?;
                self.datum_references(list)?
            }
            None => Vec::new(),
        };
        let zones = self.ix.zones.get(&id).map_or(&[][..], Vec::as_slice);
        let diameter_zone = match zones {
            [] => false,
            [zone] => self.zone(*zone)?,
            _ => return Err(Reason::Zones(zones.len())),
        };
        let name = string(base.first());
        let name = if name.is_empty() {
            self.ix.id(id)
        } else {
            name
        };
        Ok(Position {
            entity: id,
            name,
            value_mm,
            diameter_zone,
            material,
            datums,
            features: self.features(aspect)?,
        })
    }

    /// Whether a `TOLERANCE_ZONE` is a cylinder or a circle, or why it is not read.
    fn zone(&self, zone: u64) -> Res<bool> {
        let e = self.entity(zone)?;
        if e.is_complex() || e.name() != "TOLERANCE_ZONE" {
            return Err(Reason::Zone(format!("a {}", e.name())));
        }
        if self.ix.zone_definitions.contains_key(&zone) {
            return Err(Reason::Zone("projected or otherwise defined".into()));
        }
        let form = reference(e.params().get(5), zone, "expected its form")?;
        let fe = self.entity(form)?;
        if fe.name() != "TOLERANCE_ZONE_FORM" {
            return Err(Reason::Malformed {
                entity: form,
                what: "expected a TOLERANCE_ZONE_FORM",
            });
        }
        match fe.params().first().and_then(Param::as_str) {
            Some("cylindrical or circular" | "within a cylinder" | "within a circle") => Ok(true),
            Some(f @ ("spherical" | "within a sphere")) => Err(Reason::Zone(format!("'{f}'"))),
            _ => Ok(false),
        }
    }
}

/// Reads the semantic PMI of `ex`: its datums, diameters, radii and position tolerances,
/// and what it leaves out.
pub fn read(ex: &Exchange) -> Result<Pmi, Error> {
    let mut found = Vec::new();
    for (&id, e) in &ex.entities {
        if let Some(c) = candidate(e) {
            if found.len() >= MAX_ITEMS {
                return Err(Error::TooManyItems);
            }
            found.push((id, e, c));
        }
    }
    let reader = Reader {
        ex,
        ix: Index::new(ex),
    };
    let mut out = Pmi::default();
    for (id, e, c) in found {
        let kind = e.name().to_string();
        let read = match c {
            Candidate::Datum => reader.datum(id).map(|d| out.datums.push(d)),
            Candidate::Size => reader.size(id).map(|s| out.sizes.push(s)),
            Candidate::Position => reader.position(id).map(|p| out.positions.push(p)),
            Candidate::Other => {
                let what = e
                    .records
                    .iter()
                    .map(|r| r.name.as_str())
                    .find(|n| OTHER_PMI.contains(n) || OTHER_TOLERANCES.contains(n))
                    .unwrap_or_else(|| e.name());
                Err(Reason::NotRead(format!("a {what}")))
            }
        };
        if let Err(reason) = read {
            out.left_out.push(LeftOut {
                entity: id,
                kind,
                reason,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
