//! The champion notebook: the user's own build, strategy and matchup notes,
//! stored privately under [`CHAMPION_NOTES_KEY`] as one JSON document.
//!
//! The document maps a positive champion id (string key) to a record with
//! one `build` text, one `strategy` text and a `matchups` map from an enemy
//! champion id to text. Matching is by champion id only: the browse mode
//! and the chosen lane never filter a note in or out, and a matchup section
//! shows only when that exact enemy id is a visible pick of the accepted
//! draft state (see [`NoteContext`]). Mode and role therefore do not appear
//! in this module at all — there is no mode/role matching to get wrong.
//!
//! Fail-closed rules: a stored document that is not exactly this shape (or
//! breaks a bound) parses as an error and is never rewritten, normalised or
//! dropped on open, so a foreign or damaged value survives untouched until
//! the user addresses it. Unknown fields inside a record are preserved
//! verbatim through every edit. Writes validate first and reject with a
//! typed [`NoteError`]; nothing is ever truncated to fit a bound.
//!
//! This module is pure: no I/O, no clock, and note text never reaches a log,
//! a provider argument or a link from here.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value};

/// The storage key of the notebook document (`championNotes_v1`).
pub const CHAMPION_NOTES_KEY: &str = "championNotes_v1";

/// Maximum length of one text field, in Unicode characters (not bytes).
pub const MAX_FIELD_CHARS: usize = 2_000;

/// Maximum number of matchup fields per champion.
pub const MAX_MATCHUPS_PER_CHAMPION: usize = 32;

/// Maximum size of the whole serialised document, in UTF-8 bytes (1 MiB).
pub const MAX_DOCUMENT_BYTES: usize = 1024 * 1024;

/// A champion id. Ids are positive; zero and negatives never match anything.
pub type ChampionId = i64;

/// Which single-text field a [`NoteError::FieldTooLong`] refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteField {
    Build,
    Strategy,
    Matchup,
}

/// Why a notebook document or an edit was rejected. The UI maps
/// [`NoteError::code`] to a localised explanation; the message here never
/// carries note text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteError {
    /// The stored value is not a notebook document (wrong shape, a bad key,
    /// a non-string field, or a stored bound violation). Fail closed:
    /// display nothing, overwrite nothing.
    MalformedDocument,
    /// The champion id is not positive.
    InvalidChampionId,
    /// The enemy id is not positive, or equals the champion itself.
    InvalidEnemyId,
    /// A field exceeds [`MAX_FIELD_CHARS`] Unicode characters.
    FieldTooLong { field: NoteField, chars: usize },
    /// The champion already carries [`MAX_MATCHUPS_PER_CHAMPION`] matchups.
    TooManyMatchups { champion_id: ChampionId },
    /// The serialised document would exceed [`MAX_DOCUMENT_BYTES`].
    DocumentTooLarge { bytes: usize },
    /// The validated document was handed to the store but the queued write
    /// was rolled back: the stored value is unchanged and the draft stays
    /// with the user for a retry. The UI maps this to the generic
    /// `notes.saveFailed` line; the backend's refusal text never reaches
    /// note content.
    WriteFailed,
}

impl NoteError {
    /// Stable machine code for localisation in the UI layer.
    pub fn code(&self) -> &'static str {
        match self {
            NoteError::MalformedDocument => "malformed_document",
            NoteError::InvalidChampionId => "invalid_champion_id",
            NoteError::InvalidEnemyId => "invalid_enemy_id",
            NoteError::FieldTooLong { .. } => "field_too_long",
            NoteError::TooManyMatchups { .. } => "too_many_matchups",
            NoteError::DocumentTooLarge { .. } => "document_too_large",
            NoteError::WriteFailed => "write_failed",
        }
    }
}

impl fmt::Display for NoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NoteError::MalformedDocument => write!(f, "stored champion notes are malformed"),
            NoteError::InvalidChampionId => write!(f, "champion id must be positive"),
            NoteError::InvalidEnemyId => {
                write!(f, "enemy id must be positive and differ from the champion")
            }
            NoteError::FieldTooLong { field, chars } => {
                write!(
                    f,
                    "{field:?} field has {chars} characters, at most {MAX_FIELD_CHARS}"
                )
            }
            NoteError::TooManyMatchups { champion_id } => {
                write!(
                    f,
                    "champion {champion_id} already has {MAX_MATCHUPS_PER_CHAMPION} matchups"
                )
            }
            NoteError::DocumentTooLarge { bytes } => {
                write!(
                    f,
                    "champion notes document is {bytes} bytes, at most {MAX_DOCUMENT_BYTES}"
                )
            }
            NoteError::WriteFailed => write!(f, "champion notes write was rolled back"),
        }
    }
}

impl std::error::Error for NoteError {}

/// Parses a champion-id map key strictly: ASCII digits only, positive, and
/// in canonical form (no sign, no leading zeros), so `"0103"` and `"+103"`
/// are malformed rather than silently the same champion as `"103"`.
fn parse_id_key(key: &str) -> Option<ChampionId> {
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id: ChampionId = key.parse().ok()?;
    if id <= 0 || id.to_string() != key {
        return None;
    }
    Some(id)
}

fn check_champion(id: ChampionId) -> Result<(), NoteError> {
    if id <= 0 {
        return Err(NoteError::InvalidChampionId);
    }
    Ok(())
}

fn check_enemy(champion_id: ChampionId, enemy_id: ChampionId) -> Result<(), NoteError> {
    if enemy_id <= 0 || enemy_id == champion_id {
        return Err(NoteError::InvalidEnemyId);
    }
    Ok(())
}

/// Validates one incoming field text. Whitespace-only is not an error: the
/// caller removes the field instead of storing it.
fn check_field(field: NoteField, text: &str) -> Result<(), NoteError> {
    let chars = text.chars().count();
    if chars > MAX_FIELD_CHARS {
        return Err(NoteError::FieldTooLong { field, chars });
    }
    Ok(())
}

fn is_blank(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

/// The stored note of one champion as a plain view: present fields only,
/// matchups ordered by enemy id. Whitespace-only stored texts (only possible
/// from a foreign writer, since edits remove them) read as absent here but
/// stay untouched in the raw document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChampionNote {
    pub build: Option<String>,
    pub strategy: Option<String>,
    /// Enemy champion id → text, ascending by enemy id.
    pub matchups: BTreeMap<ChampionId, String>,
}

impl ChampionNote {
    pub fn is_empty(&self) -> bool {
        self.build.is_none() && self.strategy.is_none() && self.matchups.is_empty()
    }
}

/// The accepted draft state reduced to what notebook matching may see: the
/// own positive champion id and the clearly visible enemy ids, deduplicated
/// and sorted ascending. Built only from an accepted (sequence-checked)
/// champ-select state — never from the browse/search selection, and never
/// from guessed or hidden picks. An invalid own id yields no context, so
/// `None` is the "draft inactive / ended" state and shows no notes at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteContext {
    own_champion_id: ChampionId,
    visible_enemy_ids: Vec<ChampionId>,
}

impl NoteContext {
    /// Canonicalises the inputs: the own id must be positive; enemy ids are
    /// filtered to positive ids other than the own champion, deduplicated
    /// and sorted ascending — the one canonical enemy order every consumer
    /// (summary, tests) renders.
    pub fn new(
        own_champion_id: ChampionId,
        visible_enemy_ids: impl IntoIterator<Item = ChampionId>,
    ) -> Option<Self> {
        if own_champion_id <= 0 {
            return None;
        }
        let mut enemies: Vec<ChampionId> = visible_enemy_ids
            .into_iter()
            .filter(|&id| id > 0 && id != own_champion_id)
            .collect();
        enemies.sort_unstable();
        enemies.dedup();
        Some(Self {
            own_champion_id,
            visible_enemy_ids: enemies,
        })
    }

    pub fn own_champion_id(&self) -> ChampionId {
        self.own_champion_id
    }

    /// The visible enemy ids in canonical (ascending, deduplicated) order.
    pub fn visible_enemy_ids(&self) -> &[ChampionId] {
        &self.visible_enemy_ids
    }

    pub fn sees(&self, enemy_id: ChampionId) -> bool {
        self.visible_enemy_ids.contains(&enemy_id)
    }
}

/// The enemy ids of a raw enemy list (the `enemies` entries of a champ
/// select payload), canonicalised like [`NoteContext::new`]: entries whose
/// `championId` is not a positive integral number contribute nothing, so a
/// hidden or unpicked slot never invents an opponent. The caller passes
/// only the accepted payload; this helper does no sequence checking.
pub fn visible_enemy_ids(enemies: &[Value]) -> Vec<ChampionId> {
    let mut ids: Vec<ChampionId> = enemies
        .iter()
        .filter_map(|entry| entry.get("championId"))
        .filter_map(|value| match value {
            Value::Number(number) => number.as_i64().or_else(|| {
                let f = number.as_f64()?;
                if f.fract() == 0.0 && f >= 1.0 && f <= ChampionId::MAX as f64 {
                    Some(f as ChampionId)
                } else {
                    None
                }
            }),
            _ => None,
        })
        .filter(|&id| id > 0)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// One matchup section that a [`NoteContext`] may show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchupNote {
    pub enemy_id: ChampionId,
    pub text: String,
}

/// The notes a context may show: the general build/strategy texts of the own
/// champion (also with no visible enemy) and the matchup sections whose
/// enemy id is exactly a visible pick, in canonical enemy order. A stored
/// matchup for any other enemy never appears.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VisibleNotes {
    pub build: Option<String>,
    pub strategy: Option<String>,
    pub matchups: Vec<MatchupNote>,
}

impl VisibleNotes {
    pub fn is_empty(&self) -> bool {
        self.build.is_none() && self.strategy.is_none() && self.matchups.is_empty()
    }
}

/// A validated notebook document. Constructed by [`ChampionNotesDocument::parse`]
/// or an edit; the raw object is kept so unknown record fields survive.
#[derive(Debug, Clone, PartialEq)]
pub struct ChampionNotesDocument {
    raw: Map<String, Value>,
}

impl Default for ChampionNotesDocument {
    fn default() -> Self {
        Self::empty()
    }
}

impl ChampionNotesDocument {
    pub fn empty() -> Self {
        Self { raw: Map::new() }
    }

    /// Parses and fully validates a stored value. Any deviation — non-object
    /// root, non-canonical or non-positive key, non-object record, a known
    /// field of the wrong type, a bound violation — is
    /// [`NoteError::MalformedDocument`] (size violations report
    /// [`NoteError::DocumentTooLarge`]): the caller shows nothing and
    /// writes nothing back, so the foreign value is preserved as found.
    pub fn parse(raw: &Value) -> Result<Self, NoteError> {
        let object = raw.as_object().ok_or(NoteError::MalformedDocument)?;
        let bytes = serde_json::to_string(raw)
            .map(|s| s.len())
            .unwrap_or(usize::MAX);
        if bytes > MAX_DOCUMENT_BYTES {
            return Err(NoteError::DocumentTooLarge { bytes });
        }
        for (key, record) in object {
            parse_id_key(key).ok_or(NoteError::MalformedDocument)?;
            let record = record.as_object().ok_or(NoteError::MalformedDocument)?;
            for field in ["build", "strategy"] {
                if let Some(value) = record.get(field) {
                    let text = value.as_str().ok_or(NoteError::MalformedDocument)?;
                    if text.chars().count() > MAX_FIELD_CHARS {
                        return Err(NoteError::MalformedDocument);
                    }
                }
            }
            if let Some(matchups) = record.get("matchups") {
                let matchups = matchups.as_object().ok_or(NoteError::MalformedDocument)?;
                if matchups.len() > MAX_MATCHUPS_PER_CHAMPION {
                    return Err(NoteError::MalformedDocument);
                }
                for (enemy_key, text) in matchups {
                    parse_id_key(enemy_key).ok_or(NoteError::MalformedDocument)?;
                    let text = text.as_str().ok_or(NoteError::MalformedDocument)?;
                    if text.chars().count() > MAX_FIELD_CHARS {
                        return Err(NoteError::MalformedDocument);
                    }
                }
            }
        }
        Ok(Self {
            raw: object.clone(),
        })
    }

    /// Parses the stored string form. Invalid JSON is malformed, like any
    /// other foreign shape.
    pub fn parse_str(text: &str) -> Result<Self, NoteError> {
        let value: Value = serde_json::from_str(text).map_err(|_| NoteError::MalformedDocument)?;
        Self::parse(&value)
    }

    /// Whether `text` is a valid notebook document — the fail-closed check
    /// an editor runs before offering to save over a stored value.
    pub fn is_valid_raw(text: &str) -> bool {
        Self::parse_str(text).is_ok()
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    /// The champion ids with a record, ascending (canonical order).
    pub fn champion_ids(&self) -> Vec<ChampionId> {
        let mut ids: Vec<ChampionId> = self
            .raw
            .keys()
            .filter_map(|key| parse_id_key(key))
            .collect();
        ids.sort_unstable();
        ids
    }

    /// The note of one champion, or `None` for an unrecorded champion.
    pub fn get(&self, champion_id: ChampionId) -> Option<ChampionNote> {
        if champion_id <= 0 {
            return None;
        }
        let record = self.raw.get(&champion_id.to_string())?.as_object()?;
        let field = |name: &str| {
            record
                .get(name)
                .and_then(Value::as_str)
                .filter(|text| !is_blank(text))
                .map(str::to_owned)
        };
        let mut matchups = BTreeMap::new();
        if let Some(map) = record.get("matchups").and_then(Value::as_object) {
            for (enemy_key, text) in map {
                if let (Some(enemy_id), Some(text)) = (
                    parse_id_key(enemy_key),
                    text.as_str().filter(|t| !is_blank(t)),
                ) {
                    matchups.insert(enemy_id, text.to_owned());
                }
            }
        }
        Some(ChampionNote {
            build: field("build"),
            strategy: field("strategy"),
            matchups,
        })
    }

    /// The notes visible in `context`: the own champion's general texts and
    /// exactly the matchup sections for visible enemies, in canonical order.
    pub fn visible_for(&self, context: &NoteContext) -> VisibleNotes {
        let Some(note) = self.get(context.own_champion_id()) else {
            return VisibleNotes::default();
        };
        VisibleNotes {
            build: note.build,
            strategy: note.strategy,
            matchups: context
                .visible_enemy_ids()
                .iter()
                .filter_map(|&enemy_id| {
                    note.matchups.get(&enemy_id).map(|text| MatchupNote {
                        enemy_id,
                        text: text.clone(),
                    })
                })
                .collect(),
        }
    }

    /// Returns the document with the build field of `champion_id` set to
    /// `text` (`None` or whitespace-only removes the field). The receiver is
    /// unchanged; on error nothing was modified anywhere.
    pub fn set_build(
        &self,
        champion_id: ChampionId,
        text: Option<&str>,
    ) -> Result<Self, NoteError> {
        self.edit_general(champion_id, NoteField::Build, text)
    }

    /// Returns the document with the strategy field of `champion_id` set.
    pub fn set_strategy(
        &self,
        champion_id: ChampionId,
        text: Option<&str>,
    ) -> Result<Self, NoteError> {
        self.edit_general(champion_id, NoteField::Strategy, text)
    }

    fn edit_general(
        &self,
        champion_id: ChampionId,
        field: NoteField,
        text: Option<&str>,
    ) -> Result<Self, NoteError> {
        check_champion(champion_id)?;
        let key = field_key(field);
        if let Some(text) = text {
            check_field(field, text)?;
        }
        let mut next = self.raw.clone();
        let record = next
            .entry(champion_id.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let record = record.as_object_mut().ok_or(NoteError::MalformedDocument)?;
        match text {
            Some(text) if !is_blank(text) => {
                record.insert(key.to_owned(), Value::String(text.to_owned()));
            }
            _ => {
                record.remove(key);
            }
        }
        prune_empty(&mut next, champion_id);
        finish(next)
    }

    /// Returns the document with the matchup text against `enemy_id` set
    /// (`None` or whitespace-only removes that matchup). Adding a new enemy
    /// beyond [`MAX_MATCHUPS_PER_CHAMPION`] is rejected, never truncated to.
    pub fn set_matchup(
        &self,
        champion_id: ChampionId,
        enemy_id: ChampionId,
        text: Option<&str>,
    ) -> Result<Self, NoteError> {
        check_champion(champion_id)?;
        check_enemy(champion_id, enemy_id)?;
        if let Some(text) = text {
            check_field(NoteField::Matchup, text)?;
        }
        let mut next = self.raw.clone();
        let record = next
            .entry(champion_id.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let record = record.as_object_mut().ok_or(NoteError::MalformedDocument)?;
        let matchups = record
            .entry("matchups".to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        let matchups = matchups
            .as_object_mut()
            .ok_or(NoteError::MalformedDocument)?;
        let enemy_key = enemy_id.to_string();
        let adding =
            matches!(text, Some(text) if !is_blank(text)) && !matchups.contains_key(&enemy_key);
        if adding && matchups.len() >= MAX_MATCHUPS_PER_CHAMPION {
            return Err(NoteError::TooManyMatchups { champion_id });
        }
        match text {
            Some(text) if !is_blank(text) => {
                matchups.insert(enemy_key, Value::String(text.to_owned()));
            }
            _ => {
                matchups.remove(&enemy_key);
            }
        }
        // An emptied matchups map is the absence of the field, not a stored {}.
        let record = next
            .get_mut(&champion_id.to_string())
            .and_then(Value::as_object_mut)
            .ok_or(NoteError::MalformedDocument)?;
        if record
            .get("matchups")
            .and_then(Value::as_object)
            .is_some_and(Map::is_empty)
        {
            record.remove("matchups");
        }
        prune_empty(&mut next, champion_id);
        finish(next)
    }

    /// Returns the document without `champion_id`'s record. An invalid id
    /// changes nothing.
    pub fn remove_champion(&self, champion_id: ChampionId) -> Self {
        if champion_id <= 0 {
            return self.clone();
        }
        let mut raw = self.raw.clone();
        raw.remove(&champion_id.to_string());
        Self { raw }
    }

    /// The document as a JSON value, keys in canonical order (champion ids
    /// and enemy ids numeric ascending, known record fields before unknown
    /// ones sorted by key).
    pub fn to_value(&self) -> Value {
        let mut object = Map::new();
        for champion_id in self.champion_ids() {
            let key = champion_id.to_string();
            if let Some(Value::Object(record)) = self.raw.get(&key) {
                object.insert(key, canonical_record(record));
            }
        }
        Value::Object(object)
    }

    /// The canonical serialisation: champion and enemy ids numeric ascending
    /// (so `"2"` precedes `"10"`, unlike a lexicographic map order), known
    /// fields first, unknown record fields preserved after them by key.
    /// Fails rather than emitting an oversized document.
    pub fn to_json_string(&self) -> Result<String, NoteError> {
        let text =
            serde_json::to_string(&self.to_value()).map_err(|_| NoteError::MalformedDocument)?;
        if text.len() > MAX_DOCUMENT_BYTES {
            return Err(NoteError::DocumentTooLarge { bytes: text.len() });
        }
        Ok(text)
    }
}

fn field_key(field: NoteField) -> &'static str {
    match field {
        NoteField::Build => "build",
        NoteField::Strategy => "strategy",
        NoteField::Matchup => "matchups",
    }
}

/// Removes a record that an edit left completely empty (no keys at all; a
/// record holding only preserved unknown fields is not empty).
fn prune_empty(raw: &mut Map<String, Value>, champion_id: ChampionId) {
    let key = champion_id.to_string();
    let empty = raw
        .get(&key)
        .and_then(Value::as_object)
        .is_some_and(Map::is_empty);
    if empty {
        raw.remove(&key);
    }
}

/// Validates a candidate document after an edit and wraps it: the size bound
/// is the whole-document guard, checked on the canonical serialisation.
fn finish(raw: Map<String, Value>) -> Result<ChampionNotesDocument, NoteError> {
    let document = ChampionNotesDocument::from_raw_unchecked(raw);
    document.to_json_string()?;
    Ok(document)
}

impl ChampionNotesDocument {
    fn from_raw_unchecked(raw: Map<String, Value>) -> Self {
        Self { raw }
    }
}

/// The canonical record object: `build`, `strategy`, `matchups` (enemy ids
/// numeric ascending), then the unknown fields in key order, values intact.
fn canonical_record(record: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    for field in ["build", "strategy"] {
        if let Some(value) = record.get(field) {
            out.insert(field.to_owned(), value.clone());
        }
    }
    if let Some(Value::Object(matchups)) = record.get("matchups") {
        let mut enemies: Vec<(ChampionId, &str)> = matchups
            .keys()
            .filter_map(|key| parse_id_key(key).map(|id| (id, key.as_str())))
            .collect();
        enemies.sort_unstable();
        let mut ordered = Map::new();
        for (_, key) in enemies {
            if let Some(value) = matchups.get(key) {
                ordered.insert(key.to_owned(), value.clone());
            }
        }
        out.insert("matchups".to_owned(), Value::Object(ordered));
    } else if let Some(value) = record.get("matchups") {
        out.insert("matchups".to_owned(), value.clone());
    }
    let mut unknown: Vec<&String> = record
        .keys()
        .filter(|key| !matches!(key.as_str(), "build" | "strategy" | "matchups"))
        .collect();
    unknown.sort();
    for key in unknown {
        if let Some(value) = record.get(key) {
            out.insert(key.clone(), value.clone());
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(json: &str) -> ChampionNotesDocument {
        ChampionNotesDocument::parse_str(json).expect("fixture document parses")
    }

    #[test]
    fn an_empty_document_is_valid_and_serialises_empty() {
        let document = ChampionNotesDocument::parse_str("{}").unwrap();
        assert!(document.is_empty());
        assert_eq!(document.to_json_string().unwrap(), "{}");
        assert!(ChampionNotesDocument::is_valid_raw("{}"));
    }

    #[test]
    fn general_texts_show_without_any_visible_enemy() {
        let document = doc(r#"{"103":{"build":"Ludens","strategy":"Play safe"}}"#);
        let context = NoteContext::new(103, []).unwrap();
        let visible = document.visible_for(&context);
        assert_eq!(visible.build.as_deref(), Some("Ludens"));
        assert_eq!(visible.strategy.as_deref(), Some("Play safe"));
        assert!(visible.matchups.is_empty());
    }

    #[test]
    fn only_the_exactly_matching_enemy_section_shows() {
        let document =
            doc(r#"{"103":{"build":"B","matchups":{"157":"vs Yasuo","86":"vs Garen"}}}"#);
        let context = NoteContext::new(103, [86]).unwrap();
        let visible = document.visible_for(&context);
        assert_eq!(visible.matchups.len(), 1);
        assert_eq!(visible.matchups[0].enemy_id, 86);
        assert_eq!(visible.matchups[0].text, "vs Garen");

        let switched = NoteContext::new(103, [157, 999]).unwrap();
        let visible = document.visible_for(&switched);
        assert_eq!(visible.matchups.len(), 1);
        assert_eq!(visible.matchups[0].enemy_id, 157);

        let other_champion = NoteContext::new(222, [86]).unwrap();
        assert!(document.visible_for(&other_champion).is_empty());
    }

    #[test]
    fn the_context_canonicalises_enemies_and_rejects_a_non_positive_own_id() {
        let context = NoteContext::new(103, [86, 0, -5, 86, 157, 103]).unwrap();
        assert_eq!(context.visible_enemy_ids(), &[86, 157]);
        assert!(NoteContext::new(0, [86]).is_none());
        assert!(NoteContext::new(-1, []).is_none());
    }

    #[test]
    fn visible_enemy_ids_reads_only_positive_integral_picks() {
        let enemies = vec![
            serde_json::json!({"championId": 86}),
            serde_json::json!({"championId": 86.0}),
            serde_json::json!({"championId": 0}),
            serde_json::json!({"championId": -3}),
            serde_json::json!({"championId": 1.5}),
            serde_json::json!({"championId": "412"}),
            serde_json::json!({}),
            serde_json::json!({"championId": 157}),
        ];
        assert_eq!(visible_enemy_ids(&enemies), vec![86, 157]);
    }

    #[test]
    fn whitespace_only_clears_the_field_and_an_empty_record_dies() {
        let document = doc(r#"{"103":{"build":"B","strategy":"S","matchups":{"86":"M"}}}"#);
        let document = document.set_build(103, Some("  \n\t ")).unwrap();
        assert_eq!(document.get(103).unwrap().build, None);
        assert_eq!(document.get(103).unwrap().strategy.as_deref(), Some("S"));
        let document = document.set_strategy(103, None).unwrap();
        let document = document.set_matchup(103, 86, Some(" ")).unwrap();
        assert!(document.is_empty());
        assert_eq!(document.to_json_string().unwrap(), "{}");
    }

    #[test]
    fn field_bounds_count_unicode_characters_and_never_truncate() {
        let at_limit = "é".repeat(MAX_FIELD_CHARS);
        let document = ChampionNotesDocument::empty()
            .set_build(103, Some(&at_limit))
            .unwrap();
        assert_eq!(
            document
                .get(103)
                .unwrap()
                .build
                .as_ref()
                .unwrap()
                .chars()
                .count(),
            MAX_FIELD_CHARS
        );

        let over = "😀".repeat(MAX_FIELD_CHARS + 1);
        let error = ChampionNotesDocument::empty()
            .set_build(103, Some(&over))
            .unwrap_err();
        assert_eq!(
            error,
            NoteError::FieldTooLong {
                field: NoteField::Build,
                chars: MAX_FIELD_CHARS + 1,
            }
        );
        // The rejected edit changed nothing.
        assert!(ChampionNotesDocument::empty()
            .set_matchup(103, 86, Some(&over))
            .is_err());
    }

    #[test]
    fn at_most_32_matchups_and_the_33rd_is_rejected_not_dropped() {
        let mut document = ChampionNotesDocument::empty();
        for enemy in 1..=32 {
            document = document.set_matchup(103, enemy, Some("x")).unwrap();
        }
        assert_eq!(
            document.get(103).unwrap().matchups.len(),
            MAX_MATCHUPS_PER_CHAMPION
        );
        // Updating an existing enemy at the bound is fine.
        let document = document.set_matchup(103, 1, Some("y")).unwrap();
        assert_eq!(document.get(103).unwrap().matchups[&1], "y");
        let error = document.set_matchup(103, 33, Some("x")).unwrap_err();
        assert_eq!(error, NoteError::TooManyMatchups { champion_id: 103 });
        assert_eq!(
            document.get(103).unwrap().matchups.len(),
            MAX_MATCHUPS_PER_CHAMPION
        );
    }

    #[test]
    fn a_self_matchup_and_invalid_ids_are_rejected() {
        let document = ChampionNotesDocument::empty();
        assert_eq!(
            document.set_matchup(103, 103, Some("x")).unwrap_err(),
            NoteError::InvalidEnemyId
        );
        assert_eq!(
            document.set_matchup(0, 86, Some("x")).unwrap_err(),
            NoteError::InvalidChampionId
        );
        assert_eq!(
            document.set_build(-2, Some("x")).unwrap_err(),
            NoteError::InvalidChampionId
        );
    }

    #[test]
    fn unknown_record_fields_survive_every_edit_verbatim() {
        let document = doc(r#"{"103":{"build":"B","future":{"nested":[1,true]}}}"#);
        let document = document.set_strategy(103, Some("S")).unwrap();
        let document = document.set_matchup(103, 86, Some("M")).unwrap();
        let value: Value = serde_json::from_str(&document.to_json_string().unwrap()).unwrap();
        assert_eq!(
            value["103"]["future"],
            serde_json::json!({"nested": [1, true]})
        );
        // Clearing the known fields keeps the record (and its unknown field).
        let cleared = document
            .set_build(103, None)
            .unwrap()
            .set_strategy(103, None)
            .unwrap();
        let cleared = cleared.set_matchup(103, 86, None).unwrap();
        assert!(!cleared.is_empty());
        assert_eq!(cleared.get(103), Some(ChampionNote::default()));
    }

    #[test]
    fn malformed_documents_fail_closed() {
        for raw in [
            "not json",
            "[]",
            "\"103\"",
            "{\"0\":{\"build\":\"B\"}}",
            "{\"-1\":{\"build\":\"B\"}}",
            "{\"0103\":{\"build\":\"B\"}}",
            "{\"abc\":{\"build\":\"B\"}}",
            "{\"103\":\"B\"}",
            "{\"103\":{\"build\":7}}",
            "{\"103\":{\"strategy\":null}}",
            "{\"103\":{\"matchups\":{\"86\":7}}}",
            "{\"103\":{\"matchups\":{\"0\":\"M\"}}}",
            "{\"103\":{\"matchups\":[]}}",
        ] {
            assert_eq!(
                ChampionNotesDocument::parse_str(raw),
                Err(NoteError::MalformedDocument),
                "raw: {raw}",
            );
            assert!(!ChampionNotesDocument::is_valid_raw(raw), "raw: {raw}");
        }
    }

    #[test]
    fn a_stored_field_over_the_bound_is_malformed_not_clipped() {
        let long = "x".repeat(MAX_FIELD_CHARS + 1);
        let raw = format!(r#"{{"103":{{"build":"{long}"}}}}"#);
        assert_eq!(
            ChampionNotesDocument::parse_str(&raw),
            Err(NoteError::MalformedDocument)
        );
    }

    #[test]
    fn serialisation_orders_champions_and_enemies_numerically() {
        let document = ChampionNotesDocument::empty()
            .set_build(10, Some("ten"))
            .unwrap()
            .set_build(2, Some("two"))
            .unwrap()
            .set_matchup(2, 10, Some("a"))
            .unwrap()
            .set_matchup(2, 9, Some("b"))
            .unwrap();
        assert_eq!(
            document.to_json_string().unwrap(),
            r#"{"2":{"build":"two","matchups":{"9":"b","10":"a"}},"10":{"build":"ten"}}"#
        );
        assert_eq!(document.champion_ids(), vec![2, 10]);
    }

    #[test]
    fn removing_a_champion_leaves_the_rest_untouched() {
        let document = doc(r#"{"103":{"build":"B"},"222":{"build":"J"}}"#);
        let document = document.remove_champion(103);
        assert_eq!(document.champion_ids(), vec![222]);
        assert_eq!(document.remove_champion(0).champion_ids(), vec![222]);
    }

    #[test]
    fn a_document_over_one_mib_is_rejected_wholesale() {
        // ~800 champions × ~1_400 chars stays under the per-field bound but
        // passes 1 MiB as a whole; the edit that crosses the line fails.
        let text = "x".repeat(1_400);
        let mut document = ChampionNotesDocument::empty();
        let mut champion = 0;
        loop {
            champion += 1;
            match document.set_build(champion, Some(&text)) {
                Ok(next) => document = next,
                Err(NoteError::DocumentTooLarge { .. }) => break,
                Err(other) => panic!("unexpected error: {other}"),
            }
        }
        assert!(document.to_json_string().unwrap().len() <= MAX_DOCUMENT_BYTES);
        assert!(champion > 1);
    }

    #[test]
    fn stored_whitespace_texts_read_as_absent_but_are_not_rewritten() {
        let document = doc(r#"{"103":{"build":"  ","matchups":{"86":" "}}}"#);
        let note = document.get(103).unwrap();
        assert!(note.is_empty());
        // Untouched on serialisation: no silent normalisation on open.
        assert_eq!(
            document.to_json_string().unwrap(),
            r#"{"103":{"build":"  ","matchups":{"86":" "}}}"#
        );
    }
}
