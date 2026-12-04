//! Domain types for the FFXIV Raid Timeline app.
//!
//! Pure types and tiny derivations -- no UI, no I/O. The serde representation of
//! every timeline-file type is byte-compatible with files written by earlier
//! versions of the app (field names are snake_case; string unions serialize to
//! fixed strings).

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

// ─── Numeric helper ─────────────────────────────────────────────────────────

/// Rounds half toward +infinity
/// (`js_round(-2.5) == -2.0`, `js_round(2.5) == 3.0`). Rust's `f64::round`
/// rounds half away from zero, which differs for negative halves.
///
/// Computed from the fractional part rather than `floor(x + 0.5)`: that sum is
/// inexact for `0.49999999999999994` (-> 1) and for odd integers above 2^52.
pub fn js_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

// ─── String-union enums ─────────────────────────────────────────────────────

/// Declares a fieldless enum that serializes to / parses from fixed strings and
/// carries an `ALL` list (in declaration order) plus `as_str`.
macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $( $(#[$vmeta:meta])* $var:ident = $s:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        $vis enum $name {
            $( $(#[$vmeta])* #[serde(rename = $s)] $var ),+
        }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [$name] = &[ $( $name::$var ),+ ];

            /// The exact string used in the JSON files.
            pub const fn as_str(self) -> &'static str {
                match self { $( $name::$var => $s ),+ }
            }

            /// Inverse of [`Self::as_str`]; `None` for an unknown string.
            pub fn parse(s: &str) -> Option<$name> {
                match s { $( $s => Some($name::$var), )+ _ => None }
            }
        }
    };
}

string_enum! {
    pub enum DamageType {
        Magical = "magical",
        Physical = "physical",
        Unaspected = "unaspected",
    }
}

string_enum! {
    pub enum TargetPattern {
        Raidwide = "raidwide",
        Targeted = "targeted",
        Stack = "stack",
    }
}

string_enum! {
    /// Whom a mitigation reaches. `Self_` / `None_` carry a trailing underscore
    /// because `Self` is a Rust keyword and bare `None` would shadow `Option::None`
    /// under a glob import; they serialize as `"self"` / `"none"`.
    pub enum MitAffects {
        Self_ = "self",
        Target = "target",
        Party = "party",
        BossDebuff = "boss_debuff",
        /// Picker offers all 8 slots including the caster (DRK TBN).
        TargetOrSelf = "target_or_self",
        /// Planner anchor with no recipient (utility entries only).
        None_ = "none",
    }
}

string_enum! {
    /// UI discriminator. The math for an invuln is the same as 100% all-types
    /// mit; the flag exists so the timeline can render invulns distinctly.
    /// `Utility` entries are planner anchors with no % mit and no barrier.
    pub enum Mechanic {
        Mit = "mit",
        Invuln = "invuln",
        Utility = "utility",
    }
}

string_enum! {
    pub enum CoverageOverrideMode {
        ForceInclude = "force_include",
        ForceExclude = "force_exclude",
    }
}

string_enum! {
    pub enum Role {
        Tank = "tank",
        Healer = "healer",
        Melee = "melee",
        Ranged = "ranged",
        Caster = "caster",
        Unset = "unset",
    }
}

string_enum! {
    pub enum BarrierKind {
        MaxHpPct = "max_hp_pct",
    }
}

string_enum! {
    /// One of the 21 supported jobs, in role order.
    #[allow(clippy::upper_case_acronyms)] // job codes are the domain vocabulary (PLD, WAR, ...)
    pub enum Job {
        // Tanks
        PLD = "PLD",
        WAR = "WAR",
        DRK = "DRK",
        GNB = "GNB",
        // Healers
        WHM = "WHM",
        SCH = "SCH",
        AST = "AST",
        SGE = "SGE",
        // Melee DPS
        MNK = "MNK",
        DRG = "DRG",
        NIN = "NIN",
        SAM = "SAM",
        RPR = "RPR",
        VPR = "VPR",
        // Physical Ranged DPS
        BRD = "BRD",
        MCH = "MCH",
        DNC = "DNC",
        // Casters
        BLM = "BLM",
        SMN = "SMN",
        RDM = "RDM",
        PCT = "PCT",
    }
}

/// Every [`Job`] in role order, as a fixed-size array (same list as `Job::ALL`).
pub const ALL_JOBS: [Job; 21] = [
    Job::PLD,
    Job::WAR,
    Job::DRK,
    Job::GNB,
    Job::WHM,
    Job::SCH,
    Job::AST,
    Job::SGE,
    Job::MNK,
    Job::DRG,
    Job::NIN,
    Job::SAM,
    Job::RPR,
    Job::VPR,
    Job::BRD,
    Job::MCH,
    Job::DNC,
    Job::BLM,
    Job::SMN,
    Job::RDM,
    Job::PCT,
];

impl Job {
    /// The functional role this job belongs to (never `Role::Unset`).
    pub const fn role(self) -> Role {
        match self {
            Job::PLD | Job::WAR | Job::DRK | Job::GNB => Role::Tank,
            Job::WHM | Job::SCH | Job::AST | Job::SGE => Role::Healer,
            Job::MNK | Job::DRG | Job::NIN | Job::SAM | Job::RPR | Job::VPR => Role::Melee,
            Job::BRD | Job::MCH | Job::DNC => Role::Ranged,
            Job::BLM | Job::SMN | Job::RDM | Job::PCT => Role::Caster,
        }
    }
}

/// A slot's job, or the `"unset"` sentinel. Serializes as a bare string: the job
/// code (`"PLD"`) or `"unset"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JobOrUnset {
    Unset,
    Job(Job),
}

impl JobOrUnset {
    pub const fn as_str(self) -> &'static str {
        match self {
            JobOrUnset::Unset => "unset",
            JobOrUnset::Job(j) => j.as_str(),
        }
    }

    /// `"unset"` or a job code; `None` for anything else.
    pub fn parse(s: &str) -> Option<JobOrUnset> {
        if s == "unset" {
            Some(JobOrUnset::Unset)
        } else {
            Job::parse(s).map(JobOrUnset::Job)
        }
    }

    /// The concrete job, or `None` for `unset`.
    pub const fn job(self) -> Option<Job> {
        match self {
            JobOrUnset::Unset => None,
            JobOrUnset::Job(j) => Some(j),
        }
    }
}

impl From<Job> for JobOrUnset {
    fn from(j: Job) -> Self {
        JobOrUnset::Job(j)
    }
}

impl Serialize for JobOrUnset {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for JobOrUnset {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        JobOrUnset::parse(&s).ok_or_else(|| {
            de::Error::custom(format!(
                "unknown job \"{s}\" (expected a job code or \"unset\")"
            ))
        })
    }
}

// ─── Per-damage-type percentages ────────────────────────────────────────────

/// Percentages keyed by damage type or the `all` shorthand. Per-type entries
/// override the `all` shorthand. Absent keys are `None`; the JSON only carries present keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MitPerType {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magical: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unaspected: Option<f64>,
}

impl MitPerType {
    /// The empty map `{}` (no % mit; relies on barrier or utility).
    pub const NONE: MitPerType = MitPerType {
        all: None,
        magical: None,
        physical: None,
        unaspected: None,
    };

    /// `{ all: v }`.
    pub const fn with_all(v: f64) -> MitPerType {
        MitPerType {
            all: Some(v),
            ..MitPerType::NONE
        }
    }

    /// The value stored for one damage type (does NOT fall back to `all`).
    pub const fn get(&self, dt: DamageType) -> Option<f64> {
        match dt {
            DamageType::Magical => self.magical,
            DamageType::Physical => self.physical,
            DamageType::Unaspected => self.unaspected,
        }
    }

    /// The per-type value if set, else `all`, else 0 -- the percentage that applies to `dt`.
    pub fn percent_for(&self, dt: DamageType) -> f64 {
        self.get(dt).or(self.all).unwrap_or(0.0)
    }

    /// True when no key is set (`{}`).
    pub const fn is_empty(&self) -> bool {
        self.all.is_none()
            && self.magical.is_none()
            && self.physical.is_none()
            && self.unaspected.is_none()
    }

    /// True when any key is set to a non-zero value.
    pub fn has_nonzero_magnitude(&self) -> bool {
        [self.all, self.magical, self.physical, self.unaspected]
            .into_iter()
            .flatten()
            .any(|v| v != 0.0)
    }
}

// ─── Boss abilities ─────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BossAbilityType {
    pub id: String,
    pub name: String,
    /// default 0
    pub base_damage: f64,
    /// default `Magical`
    pub damage_type: DamageType,
    /// default `Raidwide`
    pub target_pattern: TargetPattern,
    /// Whether the boss is targetable during this ability. When false, every mit
    /// with `affects: boss_debuff` is excluded from the per-hit % mit walk -- the
    /// debuff can't land on an untargetable boss. Defaults to true on new types.
    /// Per-type (not per-instance): if the same ability fires in two states, the
    /// user creates a second type rather than overriding per-instance.
    pub boss_targetable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObservedDamageEntry {
    /// e.g. "Lindwurm Savage Wipe 10"
    pub source_label: String,
    /// ISO-8601
    pub imported_at: String,
    /// length 8; index = player_slot index in roster
    pub damage_per_player: Vec<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BossAbilityInstance {
    pub id: String,
    /// FK -> `BossAbilityType.id`
    pub type_id: String,
    /// seconds from pull
    pub effect_time: f64,
    /// User-picked targets for `targeted`/`stack` instances; empty for
    /// `raidwide`. Always present (defaults to `[]`).
    pub target_slot_ids: Vec<String>,
    /// Slots NOT topped to full HP before this hit -- the negative sense of the
    /// Full heal flag. A slot listed here enters this chip at its Carried HP (the
    /// previous chip's exit HP) instead of resetting to max. Empty (the default)
    /// = everyone full-healed. Entries need not reference live roster slots -- a
    /// stale id is inert (it never matches a slot).
    pub no_full_heal_slot_ids: Vec<String>,
    pub observed_damage: Vec<ObservedDamageEntry>,
}

// ─── Mitigations ────────────────────────────────────────────────────────────

/// A shield/barrier attached to a mitigation type. Sized as a fraction of the
/// recipient's max HP at the moment of application; the resulting HP-equivalent
/// pool absorbs post-% damage until it expires or is fully consumed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Barrier {
    pub kind: BarrierKind,
    pub value: f64,
}

/// A time-bounded sub-window inside a mitigation's active duration with its own
/// % reduction. Applied multiplicatively on top of the outer `mitigation_per_type`
/// at any hit time where `(hit.t - instance.t)` is within
/// `[offset_seconds, offset_seconds + duration_seconds]`. Models abilities like
/// PLD Holy Sheltron whose first 4s carry an extra mit boost (15% x 15%) before
/// stepping down to the outer mit for the remaining duration.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tier {
    /// from instance.effect_time; >= 0
    pub offset_seconds: f64,
    /// length of the inner window
    pub duration_seconds: f64,
    pub mitigation_per_type: MitPerType,
}

/// Cast-time-gated bonus reduction. If at least one entry in `requires_active`
/// has an active window covering this instance's `effect_time` on the same
/// caster slot, the bonus applies multiplicatively on top of the outer mit (and
/// any tiers) for every hit this instance covers -- for the full active
/// duration, even if the gating entry falls off mid-window. Models PLD
/// Intervention's +10% when cast under Rampart or Guardian.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConditionalBonus {
    /// mit-library entry IDs; at least one must gate
    pub requires_active: Vec<String>,
    pub mitigation_per_type: MitPerType,
}

/// A bundled mitigation-library entry (a **type**). Never deserialized from
/// timeline files; see `crate::data::mit_library`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MitigationType {
    /// "{job_short}.{ability_short}" -- stable forever
    pub id: String,
    pub name: String,
    pub job: Job,
    pub cooldown_seconds: f64,
    /// `0` is allowed for instant-effect entries (utility entries). For held
    /// abilities (`min_duration_seconds` set), this is the MAXIMUM possible active
    /// window; the floor is `min_duration_seconds`.
    pub duration_seconds: f64,
    /// Held-ability floor: the active window applied immediately, before the
    /// player extends it by holding. When set, `duration_seconds` becomes the
    /// maximum the user can drag to. Today: PLD Passage of Arms (5s floor, 23s max).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_duration_seconds: Option<f64>,
    /// Per-damage-type %. Use `all` as a shorthand when every type shares the same
    /// value. Per-type keys override `all` for that type. Invulns use `{all: 100}`
    /// together with `mechanic: Invuln`. An empty map is allowed (entry contributes
    /// no % mit; relies on barrier or utility).
    pub mitigation_per_type: MitPerType,
    pub affects: MitAffects,
    pub max_charges: u32,
    pub mechanic: Mechanic,
    /// Optional barrier/shield component. Present => the entry seeds an
    /// HP-equivalent pool on each recipient when applied. Stacks additively across
    /// instances.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barrier: Option<Barrier>,
    /// Cross-type consume relationship: the id of another mit-library entry that
    /// this entry's activation ends on the caster slot. When this mit fires, any
    /// active barrier pool of `consumes` on the caster is dropped. Used for
    /// mit-dispels-mit pairs like PCT Tempera Grassa -> Tempera Coat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumes: Option<String>,
    /// Multi-target opportunistic dispel: at this entry's effect_time, every listed
    /// type's active instance on the **caster slot only** has its window truncated
    /// at the consumer's effect_time. % mit, tiers, max-HP buffs, and
    /// conditional-bonus gating stop contributing past that moment. Barrier pools
    /// seeded before the dispel survive (locked at seed-time). No conflict flag
    /// fires when nothing is up to dispel. Mutually exclusive with `consumes`.
    /// Used today for WAR Shake It Off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumes_many: Option<Vec<String>>,
    /// Per-dispelled-effect bonus added to this entry's barrier `value` at seed
    /// time. Counted once at the consumer's effect_time as the number of distinct
    /// `consumes_many` entries actively dispelled on the caster slot. Final barrier
    /// size = (barrier.value + count x bonus)% of effective max HP, applied
    /// uniformly to every recipient. Only meaningful alongside `consumes_many` and
    /// `barrier`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barrier_bonus_per_dispelled_pct: Option<f64>,
    /// Seconds shaved off a cooldown when *this entry's* shield is fully absorbed
    /// by a boss hit. If the entry also has `consumes`, the reduction applies to
    /// the consumed entry's instance (the "parent"), not self. Absorption
    /// attribution follows the engine's consumption order: soonest-to-expire-first,
    /// oldest-applied-first tiebreak.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown_reduce_on_absorb: Option<f64>,
    /// FFXIV wiki page for this ability. Re-verify against this URL before
    /// changing any numeric value -- it is the source of truth.
    pub wiki_url: String,
    /// Irreducible modeling-caveat prose -- the *why* a number is what it is, when
    /// no other field can express it. Provenance about the model, not screen copy.
    /// Behavior the structured fields already encode is DERIVED at the view; do NOT
    /// restate it here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_notes: Option<Vec<String>>,
    /// ID of the parent mit-library entry that gates this child. A gated child can
    /// only be cast inside its parent's **execution zone** on the same caster slot,
    /// has no sub-lane of its own, and renders as an icon on the parent's bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gated_by: Option<String>,
    /// Seconds after the parent's effect_time during which this child can be cast.
    /// Only meaningful when `gated_by` is set. When omitted, defaults to the
    /// parent's `duration_seconds`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_zone_seconds: Option<f64>,
    /// Inner sub-windows that boost `mitigation_per_type` while active. Each tier
    /// applies multiplicatively on top of the outer mit for any hit whose
    /// `(hit.t - instance.t)` falls in `[offset, offset + duration]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tiers: Option<Vec<Tier>>,
    /// Identifier for a recast group shared with one or more other library entries
    /// (e.g. WAR Bloodwhetting <-> Nascent Flash). Casting any group member locks
    /// every other member out of its sub-lane for that member's effective cooldown
    /// window; the UI paints a phantom cooldown bar on the locked-out partner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_recast_group: Option<String>,
    /// Max-HP buff (percentage points above 1x). Present => during the entry's
    /// active window each recipient's effective max HP is scaled by
    /// `(1 + value/100)`. Buffs from multiple entries active on the same recipient
    /// stack multiplicatively.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_hp_buff_pct: Option<f64>,
    /// Cast-time-gated bonus reduction. Evaluated once at `inst.effect_time`
    /// against the caster slot's other in-window mits; if satisfied, applies
    /// multiplicatively on top of the outer mit (and any tiers) for every hit this
    /// instance covers. Models PLD Intervention's +10% under Rampart or Guardian.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditional_bonus: Option<ConditionalBonus>,
    /// Cross-type non-stacking slot. Library entries that share this string apply a
    /// single in-game effect (all four tank Reprisals share the "reprisal" debuff
    /// slot; BRD Troubadour / MCH Tactician / DNC Shield Samba share one party-buff
    /// slot). The damage engine treats instances within a group on the same
    /// recipient as overwriting each other -- soonest-start truncates at the next
    /// instance's effect_time. When omitted the entry stacks freely with other
    /// entries but still non-stacks with other instances of its own id (the
    /// implicit group is the type id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub non_stacking_group: Option<String>,
}

impl MitigationType {
    /// A neutral starting point for struct-update syntax, so library entries and
    /// test fixtures list only the fields they care about:
    /// `MitigationType { id: "x".into(), ..MitigationType::base() }`.
    ///
    /// Defaults: empty strings, `Job::PLD`, zero cooldown/duration, empty
    /// `mitigation_per_type`, `Self_`, one charge, `Mit`, every optional field `None`.
    pub fn base() -> MitigationType {
        MitigationType {
            id: String::new(),
            name: String::new(),
            job: Job::PLD,
            cooldown_seconds: 0.0,
            duration_seconds: 0.0,
            min_duration_seconds: None,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: None,
            consumes: None,
            consumes_many: None,
            barrier_bonus_per_dispelled_pct: None,
            cooldown_reduce_on_absorb: None,
            wiki_url: String::new(),
            reference_notes: None,
            gated_by: None,
            execution_zone_seconds: None,
            tiers: None,
            shared_recast_group: None,
            max_hp_buff_pct: None,
            conditional_bonus: None,
            non_stacking_group: None,
        }
    }
}

/// Resolve the % mit an ability applies to a given damage type. Per-type entries
/// override the "all" shorthand.
pub fn mit_percent_for(mit: &MitigationType, dt: DamageType) -> f64 {
    mit.mitigation_per_type.percent_for(dt)
}

/// Number formatting for display strings (`20` not `20.0`, `1e+21`, `1e-7`).
fn num(v: f64) -> String {
    crate::util::js_number_to_string(v)
}

/// Tooltip-friendly magnitude string. Examples: "20%" (all-types), "10% phys /
/// 5% mag" (split), "Invuln", "30% max-HP shield" (barrier-only), "40% + 15%
/// max-HP shield" (combo), "+20% max HP" (buff-only), "40% + +20% max HP" (combo),
/// "Utility" (planner anchor).
pub fn format_mit_magnitude(mit: &MitigationType) -> String {
    if mit.mechanic == Mechanic::Invuln {
        return "Invuln".to_string();
    }
    let t = &mit.mitigation_per_type;
    let mut parts: Vec<String> = Vec::new();
    if let Some(all) = t.all {
        parts.push(format!("{}%", num(all)));
    } else {
        if let Some(v) = t.physical {
            parts.push(format!("{}% phys", num(v)));
        }
        if let Some(v) = t.magical {
            parts.push(format!("{}% mag", num(v)));
        }
        if let Some(v) = t.unaspected {
            parts.push(format!("{}% unasp", num(v)));
        }
    }
    let pct = parts.join(" / ");
    let mut extras: Vec<String> = Vec::new();
    if let Some(b) = &mit.barrier {
        extras.push(format!("{}% max-HP shield", num(b.value)));
    }
    if let Some(v) = mit.max_hp_buff_pct {
        extras.push(format!("+{}% max HP", num(v)));
    }
    if pct.is_empty() && extras.is_empty() && mit.mechanic == Mechanic::Utility {
        return "Utility".to_string();
    }
    if pct.is_empty() {
        return extras.join(" + ");
    }
    if extras.is_empty() {
        return pct;
    }
    format!("{pct} + {}", extras.join(" + "))
}

/// Friendly "reaches" word from the affects enum.
///   self -> "Self" · target -> "One ally" · target_or_self -> "One ally or self"
///   party -> "Whole party" · boss_debuff -> "Boss debuff" · none -> "—"
pub fn mit_reaches_label(mit: &MitigationType) -> &'static str {
    match mit.affects {
        MitAffects::Self_ => "Self",
        MitAffects::Target => "One ally",
        MitAffects::TargetOrSelf => "One ally or self",
        MitAffects::Party => "Whole party",
        MitAffects::BossDebuff => "Boss debuff",
        MitAffects::None_ => "—",
    }
}

/// Cross-entry names looked up at the seam so [`mit_reference_notes`] stays
/// library-free (this module must not import the mit library). The caller
/// resolves these via `get_mit_by_id` / `get_shared_recast_partners` and passes
/// them in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResolvedMitRefs {
    /// `get_mit_by_id(mit.gated_by)?.name`
    pub parent_name: Option<String>,
    /// `get_shared_recast_partners(mit).map(|m| m.name)`
    pub recast_partners: Option<Vec<String>>,
    /// `mit.conditional_bonus.requires_active` -> names
    pub condition_names: Option<Vec<String>>,
}

/// The single % magnitude of a tier / conditional-bonus map (every such map
/// carries one value today). Mirrors [`format_mit_magnitude`]'s per-type handling.
fn pct_label(m: &MitPerType) -> String {
    if let Some(all) = m.all {
        return format!("{}%", num(all));
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(v) = m.physical {
        parts.push(format!("{}% phys", num(v)));
    }
    if let Some(v) = m.magical {
        parts.push(format!("{}% mag", num(v)));
    }
    if let Some(v) = m.unaspected {
        parts.push(format!("{}% unasp", num(v)));
    }
    parts.join(" / ")
}

/// Modeling notes for an ability: *derived* notes from the structured fields,
/// followed by the authored `mit.reference_notes`. Each note is one short
/// sentence. Cross-entry names come from `refs` (resolved at the modal seam).
pub fn mit_reference_notes(mit: &MitigationType, refs: &ResolvedMitRefs) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    if let Some(tiers) = &mit.tiers {
        for t in tiers {
            notes.push(format!(
                "Extra {} reduction for the first {}s.",
                pct_label(&t.mitigation_per_type),
                num(t.duration_seconds)
            ));
        }
    }
    if mit.max_hp_buff_pct.is_some() {
        notes.push(
            "Temporarily raises max HP — lifts the lethal threshold for hits in the window and sizes any shield applied during it off the larger max HP."
                .to_string(),
        );
    }
    if let (Some(cb), Some(names)) = (&mit.conditional_bonus, &refs.condition_names) {
        if !names.is_empty() {
            notes.push(format!(
                "+{} if cast while {} is active.",
                pct_label(&cb.mitigation_per_type),
                names.join(" or ")
            ));
        }
    }
    if let (Some(group), Some(partners)) = (&mit.shared_recast_group, &refs.recast_partners) {
        if !group.is_empty() && !partners.is_empty() {
            notes.push(format!("Shares a recast with {}.", partners.join(", ")));
        }
    }
    if mit
        .non_stacking_group
        .as_deref()
        .is_some_and(|g| !g.is_empty())
    {
        notes.push("Only one copy applies across the party (re-casts refresh).".to_string());
    }
    if mit.max_charges > 1 {
        notes.push(format!("{} charges.", mit.max_charges));
    }
    if mit.gated_by.is_some() {
        if let Some(parent) = refs.parent_name.as_deref().filter(|p| !p.is_empty()) {
            notes.push(format!("Castable after {parent} is activated."));
        }
    }
    if let Some(v) = mit.cooldown_reduce_on_absorb {
        notes.push(format!(
            "Cooldown drops {}s if the shield is fully absorbed.",
            num(v)
        ));
    }
    if mit.mechanic == Mechanic::Utility {
        notes.push(
            "Planner marker only — shows on the timeline but contributes nothing to the math."
                .to_string(),
        );
    }
    if mit.mechanic == Mechanic::Invuln {
        notes.push("Takes no damage for the duration.".to_string());
    }
    if let Some(extra) = &mit.reference_notes {
        notes.extend(extra.iter().cloned());
    }
    notes
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoverageOverride {
    /// FK -> `BossAbilityInstance.id`
    pub ability_instance_id: String,
    pub mode: CoverageOverrideMode,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MitigationInstance {
    pub id: String,
    /// FK -> `MitigationType.id` (a library entry)
    pub type_id: String,
    /// FK -> `PlayerSlot.id` (REQUIRED -- mits are slot-bound)
    pub player_slot_id: String,
    /// seconds from pull; cooldown begins here
    pub effect_time: f64,
    /// User-picked recipient for `affects: target` mits (Oblation, Aquaveil,
    /// Exaltation). Empty for all other affects modes AND for newly-dropped
    /// target-mits before the user picks (coverage is 0 until set).
    pub target_slot_ids: Vec<String>,
    /// Which charge-row this placement lives on (0-based). Sticky -- set at
    /// placement so that deleting one charge of a multi-charge ability does not
    /// re-flow surviving placements onto other rows. Omitted on load => derived
    /// chronologically by `charges`. Always 0 for 1-charge mits. An f64 because any
    /// non-negative number is kept (a hand-edited `1.5` loads as-is).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge_row: Option<f64>,
    pub coverage_overrides: Vec<CoverageOverride>,
    /// Link to the specific parent `MitigationInstance` this child belongs to. Set
    /// when a gated child is auto-spawned or re-added via the inspector. `None`
    /// for non-children.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_instance_id: Option<String>,
    /// User-chosen active duration for held abilities (those whose type sets
    /// `min_duration_seconds`). When absent, the engine uses the type's
    /// `min_duration_seconds`. Bounded to `[min_duration_seconds, duration_seconds]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_duration_seconds: Option<f64>,
}

/// Resolve the non-stacking grouping key for a mit type. Entries that share a
/// `non_stacking_group` string fold into one slot for both % mit truncation and
/// barrier-pool overwrite; entries without one act as their own implicit group.
pub fn non_stacking_group(ty: &MitigationType) -> &str {
    ty.non_stacking_group.as_deref().unwrap_or(&ty.id)
}

/// Whether a mit instance's recipient resolution includes a given player slot.
/// Branches on the type's `affects` mode:
///   - self / target / target_or_self: literal slot match
///   - party: every slot
///   - boss_debuff / none: never (no per-player recipient)
pub fn recipient_includes(affects: MitAffects, mit: &MitigationInstance, player_id: &str) -> bool {
    match affects {
        MitAffects::Self_ => mit.player_slot_id == player_id,
        MitAffects::Party => true,
        MitAffects::Target | MitAffects::TargetOrSelf => {
            mit.target_slot_ids.iter().any(|s| s == player_id)
        }
        MitAffects::BossDebuff | MitAffects::None_ => false,
    }
}

/// Effective active duration for a single placement. Held-ability semantics:
///   - If the type opts in via `min_duration_seconds`, the instance's
///     `held_duration_seconds` wins (the user's chosen hold time); absent -> fall
///     back to the floor (`min_duration_seconds`).
///   - Otherwise, the type's `duration_seconds` is authoritative -- any stray
///     `held_duration_seconds` on the instance is ignored. This keeps held
///     semantics strictly opt-in at the type level, so a corrupted save cannot
///     silently extend a non-held mit.
///
/// Pass `None` for the not-yet-placed case (hover ghost) to get the
/// default-at-placement.
pub fn instance_active_duration_seconds(
    ty: &MitigationType,
    instance: Option<&MitigationInstance>,
) -> f64 {
    match ty.min_duration_seconds {
        None => ty.duration_seconds,
        Some(min) => instance
            .and_then(|i| i.held_duration_seconds)
            .unwrap_or(min),
    }
}

// ─── Roster ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerSlot {
    pub id: String,
    pub job: JobOrUnset,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_label: Option<String>,
    /// Per-slot max HP, drives the per-player **Lethal** threshold. Omitted => the
    /// party-wide `PLAYER_MAX_HP` fallback applies (only for `unset` slots; a
    /// job-holding slot always materializes a concrete value). Bounded to a
    /// plausible FFXIV range at the store boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp: Option<f64>,
    /// Whether `hp` was hand-typed by the user (true, **hand-tuned**, sticky) or
    /// seeded from a **Job HP default** (absent/false, **default-derived**).
    /// Travels with the file so a recipient sees the same distinction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp_manual: Option<bool>,
    // role is DERIVED from job -- not stored. See `derive_role`.
}

impl PlayerSlot {
    /// A slot with only `id` and `job` set (no label, no HP).
    pub fn new(id: impl Into<String>, job: impl Into<JobOrUnset>) -> PlayerSlot {
        PlayerSlot {
            id: id.into(),
            job: job.into(),
            name_label: None,
            hp: None,
            hp_manual: None,
        }
    }
}

/// Roster is always exactly 8 slots; array position is the **Slot order**.
pub type Roster = [PlayerSlot; 8];

// ─── Phases ─────────────────────────────────────────────────────────────────

/// A user-annotated contiguous segment of the timeline. Phases tile
/// `[0, fight_duration_sec]` in order; an instance's phase is derived at render
/// time from which `[phase.start_time, next_phase.start_time)` interval contains
/// its effect_time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Phase {
    pub id: String,
    /// seconds from pull; structurally 0 for the first phase
    pub start_time: f64,
    /// user-given; defaults to "Phase {N}" at creation
    pub name: String,
}

// ─── Freeform Notes ─────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FreeformNote {
    pub id: String,
    pub timestamp: f64,
    /// omit => "any lane"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane_id: Option<String>,
    pub text: String,
}

// ─── Timeline File ──────────────────────────────────────────────────────────

pub const TIMELINE_SCHEMA_VERSION: u32 = 2;

/// 10:00 default fight length
pub const DEFAULT_FIGHT_DURATION_SEC: f64 = 600.0;
/// 30:00 hard cap on user-set length
pub const MAX_FIGHT_DURATION_SEC: f64 = 1800.0;

/// Pre-pull section bounds (CONTEXT.md "Pre-pull section"). The cap matches the
/// in-game /countdown maximum; no defensive lasts long enough for an earlier
/// placement to matter. The default seeds the Edit > Add Pre-pull Section menu
/// action; the user fine-tunes via the Start field.
pub const MAX_PRE_PULL_SEC: f64 = 30.0;
pub const DEFAULT_PRE_PULL_SEC: f64 = 15.0;

/// 7-digit cap on boss-ability base damage -- catches typo-zeros (10M+ is implausible)
pub const MAX_BASE_DAMAGE: f64 = 9_999_999.0;

/// User-given name fields (fight name, boss name, type name, phase name, slot
/// label) -- prevents pasted-document overflow without constraining real names.
pub const MAX_NAME_LEN: usize = 80;

/// User-given description fields (boss ability description, freeform notes) --
/// room for a paragraph or two; newlines preserved.
pub const MAX_DESC_LEN: usize = 1000;

/// Hard caps for the four unbounded collections in the file. Sized at roughly
/// 5-10x a realistic L100 savage fight so a planner never bumps them, but a
/// malicious or runaway import is rejected before it can freeze the canvas.
pub const MAX_BOSS_ABILITY_TYPES: usize = 200;
pub const MAX_BOSS_ABILITY_INSTANCES: usize = 1000;
pub const MAX_MITIGATION_INSTANCES: usize = 2000;
pub const MAX_PHASES: usize = 50;

/// Hard cap on the JSON string length passed to deserialize (10 MB). Blocks a
/// 100 MB adversarial or runaway file from freezing the UI on parse.
pub const MAX_IMPORT_CHARS: usize = 10_485_760;

/// The timeline-level metadata block of a [`TimelineFile`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineMetadata {
    /// user-given fight name
    pub name: String,
    /// user-given boss name shown on the BOSS lane label
    pub boss_name: String,
    /// fight length (End); canvas cannot extend past this
    pub fight_duration_sec: f64,
    /// Pre-pull section size: how far before the pull the timeline extends
    /// (Start = -pre_pull_duration_sec). Only mitigation instances may sit there.
    /// Optional + absent => 0 so every existing v2 file keeps loading unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_pull_duration_sec: Option<f64>,
    /// ISO-8601
    pub created_at: String,
    /// ISO-8601
    pub updated_at: String,
}

/// The whole document (`.fftl`). `schema_version` must equal
/// [`TIMELINE_SCHEMA_VERSION`] and `kind` must be `"timeline"`; strict validation
/// of both belongs to the deserializer layer -- here they just round-trip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineFile {
    pub schema_version: u32,
    pub kind: String,
    pub metadata: TimelineMetadata,
    pub roster: Roster,
    pub boss_ability_types: Vec<BossAbilityType>,
    pub boss_ability_instances: Vec<BossAbilityInstance>,
    pub mitigation_instances: Vec<MitigationInstance>,
    /// Phase list. `[]` = no phase UI; otherwise length >= 2 and
    /// `first.start_time == 0` by invariant.
    pub phases: Vec<Phase>,
    pub freeform_notes: Vec<FreeformNote>,
}

/// Boss-timeline export file (`.ffbt`): a scoped slice of a [`TimelineFile`]
/// carrying only the boss timeline (types + instances) and the timeline-level
/// fields needed to interpret it. `kind` is `"boss_timeline"`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BossTimelineFile {
    pub schema_version: u32,
    pub kind: String,
    pub boss_name: String,
    pub fight_duration_sec: f64,
    pub boss_ability_types: Vec<BossAbilityType>,
    pub boss_ability_instances: Vec<BossAbilityInstance>,
    pub phases: Vec<Phase>,
}

// ─── Derivations ────────────────────────────────────────────────────────────

pub fn derive_role(job: JobOrUnset) -> Role {
    match job {
        JobOrUnset::Unset => Role::Unset,
        JobOrUnset::Job(j) => j.role(),
    }
}

/// A boss ability instance's effective damage/pattern (see [`resolve_boss_ability`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedBossAbility {
    pub damage: f64,
    pub target_pattern: TargetPattern,
    pub damage_type: DamageType,
}

/// Resolve a boss ability instance's effective damage/pattern. Type-level edits
/// propagate to every instance -- there are no per-instance overrides.
pub fn resolve_boss_ability(
    _instance: &BossAbilityInstance,
    ty: &BossAbilityType,
) -> ResolvedBossAbility {
    ResolvedBossAbility {
        damage: ty.base_damage,
        target_pattern: ty.target_pattern,
        damage_type: ty.damage_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mit_library::get_mit_by_id;

    fn by_id(id: &str) -> &'static MitigationType {
        get_mit_by_id(id).unwrap_or_else(|| panic!("mit-library has no entry \"{id}\""))
    }

    // ─── mit_reaches_label ────────────────────────────────────────────────────

    #[test]
    fn mit_reaches_label_maps_affects_to_label() {
        let cases = [
            (MitAffects::Self_, "Self"),
            (MitAffects::Target, "One ally"),
            (MitAffects::TargetOrSelf, "One ally or self"),
            (MitAffects::Party, "Whole party"),
            (MitAffects::BossDebuff, "Boss debuff"),
            (MitAffects::None_, "—"),
        ];
        for (affects, label) in cases {
            let mit = MitigationType {
                affects,
                ..MitigationType::base()
            };
            assert_eq!(
                mit_reaches_label(&mit),
                label,
                "affects {}",
                affects.as_str()
            );
        }
    }

    // ─── mit_reference_notes ──────────────────────────────────────────────────

    #[test]
    fn derives_the_first_4s_note_for_a_tiered_ability_holy_sheltron() {
        assert_eq!(
            mit_reference_notes(by_id("pld.holy_sheltron"), &ResolvedMitRefs::default()),
            vec!["Extra 15% reduction for the first 4s.".to_string()]
        );
    }

    #[test]
    fn derives_the_charges_note_for_a_2_charge_ability_oblation() {
        assert!(
            mit_reference_notes(by_id("drk.oblation"), &ResolvedMitRefs::default())
                .contains(&"2 charges.".to_string())
        );
    }

    #[test]
    fn derives_the_gated_note_for_a_gated_child_given_parent_name_tempera_grassa() {
        let refs = ResolvedMitRefs {
            parent_name: Some("Tempera Coat".to_string()),
            ..Default::default()
        };
        let notes = mit_reference_notes(by_id("pct.tempera_grassa"), &refs);
        assert!(notes.contains(&"Castable after Tempera Coat is activated.".to_string()));
    }

    #[test]
    fn derives_the_shared_slot_note_for_a_non_stacking_member_reprisal() {
        assert!(
            mit_reference_notes(by_id("pld.reprisal"), &ResolvedMitRefs::default()).contains(
                &"Only one copy applies across the party (re-casts refresh).".to_string()
            )
        );
    }

    #[test]
    fn appends_authored_reference_notes_guardian() {
        assert!(
            mit_reference_notes(by_id("pld.guardian"), &ResolvedMitRefs::default()).contains(
                &"Shield is an approximation — a flat 15% of max HP; in-game it scales with cure potency, which the app doesn't model.".to_string()
            )
        );
    }

    #[test]
    fn returns_empty_for_a_plain_ability_rampart() {
        assert_eq!(
            mit_reference_notes(by_id("pld.rampart"), &ResolvedMitRefs::default()),
            Vec::<String>::new()
        );
    }

    // ─── Additional coverage for the helpers ─

    #[test]
    fn js_round_rounds_half_toward_positive_infinity() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(-2.6), -3.0);
        assert_eq!(js_round(110_000.000_000_000_01), 110_000.0);
    }

    #[test]
    fn js_round_is_exact_where_adding_one_half_rounds_up() {
        // `floor(x + 0.5)` is inexact for these inputs.
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert_eq!(js_round(4_503_599_627_370_497.0), 4_503_599_627_370_497.0);
        assert_eq!(js_round(4_503_599_627_370_499.0), 4_503_599_627_370_499.0);
        assert_eq!(js_round(-0.49999999999999994), 0.0);
        assert_eq!(js_round(9_007_199_254_740_993.0), 9_007_199_254_740_992.0);
        assert_eq!(js_round(0.5), 1.0);
        assert_eq!(js_round(-0.5), 0.0);
        assert_eq!(js_round(-0.5000000000000001), -1.0);
        assert!(js_round(f64::NAN).is_nan());
        assert_eq!(js_round(f64::INFINITY), f64::INFINITY);
        assert_eq!(js_round(f64::NEG_INFINITY), f64::NEG_INFINITY);
    }

    #[test]
    fn job_or_unset_serializes_as_bare_string() {
        assert_eq!(
            serde_json::to_string(&JobOrUnset::Job(Job::PLD))
                .ok()
                .as_deref(),
            Some("\"PLD\"")
        );
        assert_eq!(
            serde_json::to_string(&JobOrUnset::Unset).ok().as_deref(),
            Some("\"unset\"")
        );
        let j: Result<JobOrUnset, _> = serde_json::from_str("\"unset\"");
        assert_eq!(j.ok(), Some(JobOrUnset::Unset));
        let j: Result<JobOrUnset, _> = serde_json::from_str("\"nope\"");
        assert!(j.is_err());
    }

    #[test]
    fn enums_round_trip_through_json_strings() {
        for j in Job::ALL {
            let s = serde_json::to_string(j).unwrap_or_default();
            assert_eq!(s, format!("\"{}\"", j.as_str()));
            assert_eq!(Job::parse(j.as_str()), Some(*j));
        }
        assert_eq!(Job::ALL.len(), 21);
        assert_eq!(Job::ALL, &ALL_JOBS[..]);
        assert_eq!(
            serde_json::to_string(&MitAffects::Self_).ok().as_deref(),
            Some("\"self\"")
        );
        assert_eq!(
            serde_json::to_string(&MitAffects::None_).ok().as_deref(),
            Some("\"none\"")
        );
        assert_eq!(
            serde_json::to_string(&MitAffects::TargetOrSelf)
                .ok()
                .as_deref(),
            Some("\"target_or_self\"")
        );
    }

    #[test]
    fn derive_role_matches_the_ts_table() {
        assert_eq!(derive_role(JobOrUnset::Unset), Role::Unset);
        assert_eq!(derive_role(Job::PLD.into()), Role::Tank);
        assert_eq!(derive_role(Job::SGE.into()), Role::Healer);
        assert_eq!(derive_role(Job::VPR.into()), Role::Melee);
        assert_eq!(derive_role(Job::DNC.into()), Role::Ranged);
        assert_eq!(derive_role(Job::PCT.into()), Role::Caster);
    }

    #[test]
    fn timeline_file_optional_fields_are_omitted_when_none() {
        let slot = PlayerSlot::new("s0", Job::DRK);
        let json = serde_json::to_value(&slot).unwrap_or_default();
        assert_eq!(json, serde_json::json!({ "id": "s0", "job": "DRK" }));
        let inst = MitigationInstance::default();
        let json = serde_json::to_value(&inst).unwrap_or_default();
        assert!(json.get("charge_row").is_none());
        assert!(json.get("parent_instance_id").is_none());
        assert!(json.get("held_duration_seconds").is_none());
    }

    #[test]
    fn format_mit_magnitude_matches_documented_examples() {
        assert_eq!(format_mit_magnitude(by_id("pld.rampart")), "20%");
        assert_eq!(
            format_mit_magnitude(by_id("drk.dark_mind")),
            "10% phys / 20% mag"
        );
        assert_eq!(format_mit_magnitude(by_id("pld.hallowed_ground")), "Invuln");
        assert_eq!(
            format_mit_magnitude(by_id("blm.manaward")),
            "30% max-HP shield"
        );
        assert_eq!(
            format_mit_magnitude(by_id("pld.guardian")),
            "40% + 15% max-HP shield"
        );
        assert_eq!(
            format_mit_magnitude(by_id("war.thrill_of_battle")),
            "+20% max HP"
        );
        assert_eq!(
            format_mit_magnitude(by_id("gnb.great_nebula")),
            "40% + +20% max HP"
        );
        assert_eq!(format_mit_magnitude(by_id("ast.macrocosmos")), "Utility");
    }

    #[test]
    fn format_mit_magnitude_formats_numbers_like_js_template_literals() {
        // 1e21 formats as "1e+21", 1e-7 as "1e-7" and -0 as "0".
        let mut m = by_id("pld.rampart").clone();
        m.mitigation_per_type = MitPerType::with_all(1e21);
        assert_eq!(format_mit_magnitude(&m), "1e+21%");
        m.mitigation_per_type = MitPerType::with_all(1e-7);
        assert_eq!(format_mit_magnitude(&m), "1e-7%");
        m.mitigation_per_type = MitPerType::with_all(-0.0);
        assert_eq!(format_mit_magnitude(&m), "0%");
    }
}
