//! Data Dragon: static Riot data from the official CDN. No API key needed.
//! It loads the champion list of the latest patch and provides
//! championId -> ChampInfo (name, tags, info values). Champion names follow
//! the UI language (uiLang_v1 from storage, silent fallback to de_DE), so ko
//! and es users do not see German names in an otherwise localized UI.
//!
//! The load is demand-driven. The boot only [`register`]s the data folder and
//! touches no network, so an offline start does no external work. A draft or
//! game ([`is_demand_phase`], or a running game without client) asks through
//! [`refresh`]; a command that needs the names right now awaits [`ensure`].
//! One attempt runs at a time, a filled map ends every further request, and
//! a failed background load retries only while the draft or game that asked
//! still stands.

use crate::backend::Backend;
use crate::fetch::{Fetch, ReqwestFetch};
use crate::host::Handle;
use crate::lock_ext::{LockExt, RwLockExt};
use crate::storage::Storage;
use companion_ipc::events::EventName;
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Duration;

/// Pause between two failed background attempts.
const RETRY_PAUSE: Duration = Duration::from_secs(15);

/// Data Dragon fields per champion that the UI and the draft heuristic need.
/// `tags` are Riot's class labels (e.g. ["Fighter","Tank"]). The `info_*` values
/// are Riot's rough 0-10 ratings. All of it comes from the same champion.json.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChampInfo {
    pub name: String,
    /// Data Dragon ID ("Ahri", "MonkeyKing"). Base slug for the provider
    /// endpoints, such as the pick advisor's per-candidate synergies.
    pub slug: String,
    pub tags: Vec<String>,
    pub info_attack: u8,
    pub info_defense: u8,
    pub info_magic: u8,
}

impl ChampInfo {
    pub(crate) fn has_traits(&self) -> bool {
        self.tags.iter().any(|tag| !tag.trim().is_empty())
            || self.info_attack != 0
            || self.info_defense != 0
            || self.info_magic != 0
    }
}

pub type ChampMap = Arc<RwLock<HashMap<i64, ChampInfo>>>;

/// The champion map of one Data Dragon locale.
type LoadedChampions = (HashMap<i64, ChampInfo>, Option<String>);
type LoadFuture = Pin<Box<dyn Future<Output = anyhow::Result<LoadedChampions>> + Send>>;

/// Whether a gameflow phase needs the champion names: the draft and the
/// running game. Lobby, queue and the end-of-game phases do not.
pub(crate) fn is_demand_phase(phase: &str) -> bool {
    matches!(
        phase,
        "ChampSelect" | "GameStart" | "InProgress" | "Reconnect"
    )
}

#[derive(Default)]
pub(crate) struct Demand {
    data_dir: OnceLock<PathBuf>,
    /// The Data Dragon patch of the champion map now loaded. It is replaced
    /// with every load, so after a game patch the traits name the new patch.
    version: RwLock<Option<String>>,
    gate: tokio::sync::Mutex<Option<tokio::time::Instant>>,
    background: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

pub(crate) fn register(app: &Handle, data_dir: PathBuf) {
    let _ = app.backend().state.champion_load.data_dir.set(data_dir);
}

/// The LCU can disappear while the game stays open. Each source releases
/// demand independently, so a disconnect alone cannot retire a live load.
pub(crate) fn refresh(app: &Handle) {
    let state = app.backend().state;
    let demand = &state.champion_load;
    let Some(dir) = demand.data_dir.get() else {
        return;
    };
    let connected = state.current_lcu.lock_recover().is_some();
    if state.in_game.load(Ordering::Acquire)
        || (connected && is_demand_phase(&state.gameflow_phase.lock_recover()))
    {
        if !is_filled(app.backend().champions) {
            demand.request_with(app, production_loader(dir.clone()), RETRY_PAUSE);
        }
    } else {
        demand.stop();
    }
}

fn is_filled(champions: &ChampMap) -> bool {
    !champions.read_recover().is_empty()
}

/// A foreground command owns its own attempt, never the retry loop.
pub(crate) async fn ensure(backend: &Backend<'_>) {
    let demand = &backend.state.champion_load;
    if !is_filled(backend.champions) {
        if let Some(dir) = demand.data_dir.get() {
            let _ = demand
                .attempt(backend, &production_loader(dir.clone()), true)
                .await;
        }
    }
}

/// The production load: Data Dragon over HTTP into `dir`, the folder of the
/// static catalogs, where champion.json is kept per patch and locale.
fn production_loader(dir: PathBuf) -> impl Fn(&'static str) -> LoadFuture + Send + Sync + 'static {
    move |locale| {
        let dir = dir.clone();
        Box::pin(async move {
            // No expect(): a panic during client build (TLS init) would kill the
            // loader silently. The error takes the same retry path as a fetch error.
            let http = ReqwestFetch::new()?;
            fetch_champions(&http, &dir, locale).await
        })
    }
}

impl Demand {
    pub(crate) fn version(&self) -> Option<String> {
        self.version.read_recover().clone()
    }

    fn stop(&self) {
        if let Some(task) = self.background.lock_recover().take() {
            task.abort();
        }
    }

    fn request_with<L>(&self, app: &Handle, load: L, pause: Duration)
    where
        L: Fn(&'static str) -> LoadFuture + Send + Sync + 'static,
    {
        let mut task = self.background.lock_recover();
        if task.as_ref().is_some_and(|task| !task.is_finished())
            || is_filled(app.backend().champions)
        {
            return;
        }
        let app = app.clone();
        *task = Some(app.runtime().spawn(async move {
            let backend = app.backend();
            while let Err(error) = backend.state.champion_load.attempt(&backend, &load, false).await {
                let _ = backend.events.publish(
                    EventName::Status,
                    serde_json::json!({ "source": "ddragon", "state": format!("Laden fehlgeschlagen ({error}), Retry in 15s") }),
                );
                tokio::time::sleep(pause).await;
            }
        }));
    }

    /// One load under the gate. A map another attempt filled meanwhile ends it
    /// without a request. The locale is read per attempt, so a retry sees
    /// uiLang_v1 once storage is up; after the first success the names are
    /// fixed and a language change applies on next start.
    async fn attempt<L>(
        &self,
        backend: &Backend<'_>,
        load: &L,
        foreground: bool,
    ) -> anyhow::Result<()>
    where
        L: Fn(&'static str) -> LoadFuture,
    {
        let mut failure = self.gate.lock().await;
        if is_filled(backend.champions)
            || (foreground && failure.is_some_and(|at| at.elapsed() < RETRY_PAUSE))
        {
            return Ok(());
        }
        let (champs, version) = load(ddragon_locale(&ui_locale(backend.storage)))
            .await
            .inspect_err(|_| *failure = Some(tokio::time::Instant::now()))?;
        *failure = None;
        let count = champs.len();
        {
            let mut map = backend.champions.write_recover();
            // The version belongs to the map it came with; both change together.
            *self.version.write_recover() = version;
            *map = champs;
        }
        let _ = backend.events.publish(
            EventName::Status,
            serde_json::json!({ "source": "ddragon", "state": format!("{count} Champions geladen") }),
        );
        Ok(())
    }
}

/// Reads the UI language synchronously from storage (uiLang_v1: "en"|"de"|"es"|"ko").
/// Returns an empty string on failure, and ddragon_locale then falls back to de_DE.
/// This must never block the champion load, so it fails silently.
fn ui_locale(storage: &Storage) -> String {
    // The renderer stores the raw value ("de"); the shared read also handles
    // values that were accidentally JSON-stringified.
    storage
        .read_app_state_string(companion_core::prefs::keys::UI_LANG_V1)
        .unwrap_or_default()
}

/// Maps a UI language code to a Data Dragon locale. Only the four languages the
/// UI supports (ui/i18n.js) have a mapping. Anything else (empty, unknown, the
/// fr easter egg) falls back silently to de_DE. A champion name in another
/// language is better than no name.
fn ddragon_locale(app_locale: &str) -> &'static str {
    match app_locale {
        "en" => "en_US",
        "es" => "es_ES",
        "ko" => "ko_KR",
        // "de" and all unknown values
        _ => "de_DE",
    }
}

async fn fetch_champions<F: Fetch>(
    fetch: &F,
    data_dir: &Path,
    locale: &str,
) -> anyhow::Result<LoadedChampions> {
    let data = crate::static_data::champion_list(fetch, data_dir, locale).await?;
    let version = data["version"].as_str().filter(|v| !v.is_empty());
    Ok((parse_champion_data(&data)?, version.map(str::to_owned)))
}

/// Builds the champion map from champion.json. It is a pure function that skips
/// entries without a numeric `key` and reads fields defensively through
/// parse_champ. An empty list is an error, not Ok. Otherwise the loader would
/// install an empty map as success and the UI would silently show no champion names.
fn parse_champion_data(data: &Value) -> anyhow::Result<HashMap<i64, ChampInfo>> {
    let mut map = HashMap::new();
    if let Some(obj) = data["data"].as_object() {
        for champ in obj.values() {
            // "key" is the numeric ID as a string. "name" is the display name.
            if let (Some(id), Some(name)) = (
                champ["key"].as_str().and_then(|k| k.parse::<i64>().ok()),
                champ["name"].as_str(),
            ) {
                map.insert(id, parse_champ(name, champ));
            }
        }
    }
    anyhow::ensure!(!map.is_empty(), "leere Champion-Liste");
    Ok(map)
}

/// Builds a ChampInfo from one champion.json entry. Missing `tags` or `info`
/// fall back to empty or 0. Values are never invented.
fn parse_champ(name: &str, champ: &Value) -> ChampInfo {
    let tags = champ["tags"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let info = &champ["info"];
    let read = |key: &str| info[key].as_u64().unwrap_or(0).min(10) as u8;
    ChampInfo {
        name: name.to_string(),
        slug: champ["id"].as_str().unwrap_or("").to_string(),
        tags,
        info_attack: read("attack"),
        info_defense: read("defense"),
        info_magic: read("magic"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Typical champion.json entry. The values are distinct, so a mismatch
    /// shows up in the asserts.
    fn champ_entry(key: &str, name: &str, id: &str) -> Value {
        serde_json::json!({
            "key": key,
            "name": name,
            "id": id,
            "tags": ["Fighter", "Tank"],
            "info": { "attack": 8, "defense": 4, "magic": 3 },
        })
    }

    #[test]
    fn happy_path_pinnt_slug_quelle_als_ddragon_id() {
        // name and id differ on purpose. The provider-endpoint slug (pick advisor)
        // is Riot's Data Dragon `id` ("MonkeyKing"), not the display name.
        let data = serde_json::json!({
            "data": { "Aatrox": champ_entry("266", "Aatrox", "MonkeyKing") }
        });
        let map = parse_champion_data(&data).unwrap();
        let champ = map.get(&266).expect("numerischer key 266 geparsed");
        assert_eq!(champ.name, "Aatrox");
        assert_eq!(champ.slug, "MonkeyKing");
        assert_eq!(champ.tags, ["Fighter", "Tank"]);
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (8, 4, 3)
        );
    }

    #[test]
    fn parse_champ_fehlende_felder_fallen_defensiv_zurueck() {
        // Without tags or info: an empty Vec and 0/0/0. Nothing is invented.
        let champ = parse_champ("Ahri", &serde_json::json!({ "id": "Ahri" }));
        assert!(champ.tags.is_empty());
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (0, 0, 0)
        );
    }

    #[test]
    fn parse_champ_klemmt_info_ueber_zehn() {
        // Data Dragon promises 0-10. Values above 10 are clamped.
        let champ = parse_champ(
            "Kayle",
            &serde_json::json!({ "id": "Kayle", "info": { "attack": 12, "defense": 10, "magic": 11 } }),
        );
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (10, 10, 10)
        );
    }

    #[test]
    fn parse_champ_ohne_id_liefert_leeren_slug() {
        let champ = parse_champ("Ohne", &serde_json::json!({ "name": "Ohne" }));
        assert_eq!(champ.slug, "");
    }

    #[test]
    fn parse_champion_data_skippt_kaputte_keys_und_meldet_leer_als_fehler() {
        // A non-numeric key is skipped. The other entries still load.
        let data = serde_json::json!({
            "data": {
                "Broken": serde_json::json!({ "key": "abc", "name": "Defekt", "id": "Broken" }),
                "MonkeyKing": champ_entry("62", "Wukong", "MonkeyKing"),
            }
        });
        let map = parse_champion_data(&data).unwrap();
        assert_eq!(map.len(), 1);
        assert!(map.contains_key(&62));

        // An empty data section and a missing data section both return Err, not
        // Ok(0). Otherwise the loader would install an empty map as success.
        let err = parse_champion_data(&serde_json::json!({ "data": {} })).unwrap_err();
        assert!(err.to_string().contains("leere Champion-Liste"), "{err}");
        assert!(parse_champion_data(&serde_json::json!({})).is_err());
    }

    /// A loader that fails `failures` times, then serves one champion. `calls`
    /// counts every attempt that reached the network seam.
    fn counting_loader(
        calls: &Arc<std::sync::atomic::AtomicUsize>,
        failures: usize,
    ) -> impl Fn(&'static str) -> LoadFuture + Send + Sync + 'static {
        let calls = Arc::clone(calls);
        move |_locale| {
            let attempt = calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                anyhow::ensure!(attempt >= failures, "offline");
                Ok((
                    HashMap::from([(266, parse_champ("Aatrox", &serde_json::json!({})))]),
                    Some("16.24.1".into()),
                ))
            })
        }
    }

    #[test]
    fn only_draft_and_game_phases_ask_for_champions() {
        for phase in ["ChampSelect", "GameStart", "InProgress", "Reconnect"] {
            assert!(is_demand_phase(phase), "{phase}");
        }
        for phase in [
            "",
            "None",
            "Lobby",
            "Matchmaking",
            "ReadyCheck",
            "EndOfGame",
        ] {
            assert!(!is_demand_phase(phase), "{phase}");
        }
    }

    #[tokio::test]
    async fn champion_load_is_single_flight_and_leaving_the_game_cancels_the_retry_timer() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let backend = app.backend();
        let demand = &backend.state.champion_load;
        let mut events = backend.events.subscribe_lossless();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        ensure(&backend).await;
        register(&app, PathBuf::from("unused"));
        refresh(&app);
        assert!(demand.background.lock_recover().is_none());
        assert!(events.try_recv().is_err());
        backend.state.in_game.store(true, Ordering::Release);
        for _ in 0..2 {
            demand.request_with(&app, counting_loader(&calls, 1), RETRY_PAUSE);
        }
        assert!(events
            .recv()
            .await
            .unwrap()
            .payload
            .get()
            .contains("offline"));
        demand
            .attempt(&backend, &counting_loader(&calls, 1), true)
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        refresh(&app);
        let abort = demand
            .background
            .lock_recover()
            .as_ref()
            .unwrap()
            .abort_handle();
        assert!(!abort.is_finished());
        backend.state.in_game.store(false, Ordering::Release);
        refresh(&app);
        tokio::task::yield_now().await;
        assert!(abort.is_finished());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        demand.request_with(&app, counting_loader(&calls, 1), RETRY_PAUSE);
        assert!(events
            .recv()
            .await
            .unwrap()
            .payload
            .get()
            .contains("1 Champions geladen"));
        assert_eq!(backend.champions.read_recover().len(), 1);
        assert_eq!(demand.version().as_deref(), Some("16.24.1"));
        ensure(&backend).await;
        demand.request_with(&app, counting_loader(&calls, 1), RETRY_PAUSE);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn ddragon_locale_mappt_ui_sprachen_und_faellt_auf_de_zurueck() {
        assert_eq!(ddragon_locale("en"), "en_US");
        assert_eq!(ddragon_locale("de"), "de_DE");
        assert_eq!(ddragon_locale("es"), "es_ES");
        assert_eq!(ddragon_locale("ko"), "ko_KR");
        // Fallback: empty, unknown, and the fr easter egg.
        assert_eq!(ddragon_locale(""), "de_DE");
        assert_eq!(ddragon_locale("fr"), "de_DE");
        assert_eq!(ddragon_locale("klingonisch"), "de_DE");
    }
}
