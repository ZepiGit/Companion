/**
 * TypeScript type definitions for Tauri commands
 * Auto-generated from src-tauri/src/main.rs and related modules
 */

// ============================================================================
// Complex Return Types
// ============================================================================

interface OverlayControlSnapshot {
  enabled: boolean;
  revision: number;
}

interface JungleTrackerConfig {
  enabled: boolean;
  heatmapEnabled: boolean;
  calloutsEnabled: boolean;
  /** Backend akzeptiert 10..300; die UI bietet 10..30 in 5er-Schritten. */
  lostAfterSeconds: number;
}

interface JungleRect { x: number; y: number; width: number; height: number; }

interface JungleProbabilityFrame {
  type: 'jungler_probability';
  champion: string;
  cells: Array<{ x: number; y: number; p: number }>;
  unseen_s: number;
  spread: number;
  is_dead: boolean;
  respawn_in_s: number | null;
  game_time: number | null;
  /** Sensor-Empfang, Unix-Sekunden. */
  timestamp: number;
}

interface JungleSighting {
  type: 'jungler_sighting';
  champion: string;
  location: string;
  region: string;
  unseen_s: number;
  game_time: number | null;
  /** Unix-Sekunden. */
  timestamp: number;
  reason: 'appeared' | 'moved';
}

interface JungleTrackerSnapshot {
  schemaVersion: 1;
  revision: number;
  sessionKey: string | null;
  gameTime: number | null;
  status: 'disabled' | 'waiting_game' | 'unsupported' | 'needs_calibration' | 'loading_icons' | 'tracking' | 'unavailable';
  reason: string | null;
  config: JungleTrackerConfig;
  observedAtUnixMs: number;
  /** minimapRectPx ist Client-relativ (physische Pixel), gameClientRectPx global. */
  geometry: { gameClientRectPx: JungleRect; minimapRectPx: JungleRect } | null;
  jungler: {
    champion: string;
    championId: number;
    isDead: boolean;
    respawnSeconds: number | null;
    location: string | null;
    region: string | null;
    lastKnownLocation: string | null;
    miaDuration: number;
    isMia: boolean;
    lastSeenAtGameTime: number | null;
  } | null;
  probability: JungleProbabilityFrame | null;
  sighting: JungleSighting | null;
}

interface JungleCalibrationProposal {
  layoutKey: string;
  rect: JungleRect;
  confidence: number;
}

interface NativeOverlayStatus {
  revision: number;
  state: 'starting' | 'listening' | 'connected' | 'disconnected' | 'unavailable';
  connected: boolean;
  clientPid: number | null;
  gameClientMatched: boolean;
  lastError: string | null;
}

interface NativeOverlayEvidence {
  gameId: number;
  sessionKey: string;
  observedAtUnixMs: number;
  gameClientRectPx: { x: number; y: number; width: number; height: number };
}

interface NativeMinimapFrame {
  evidenceBinding: NativeOverlayEvidence;
  markers: Array<{
    xPx: number; yPx: number; text: string; remainingSeconds: number;
    source: 'manual' | 'live';
    kind: 'jungle' | 'heal' | 'dragon' | 'baron' | 'inhibitor';
  }>;
}


interface DraftIntelTeam {
  bans: number[];
  picks: number[];
}

interface DraftIntel {
  blue: DraftIntelTeam;
  red: DraftIntelTeam;
  phase: string;
  timer: number;
}

interface MatchParticipant {
  puuid: string;
  championId: number;
  championName: string;
  summonerName: string;
  kills: number;
  deaths: number;
  assists: number;
  goldEarned: number;
  totalDamageDealtToChampions: number;
  items: number[];
  win: boolean;
}

interface MatchDetail {
  gameId: number;
  gameCreation: number;
  gameDuration: number;
  queueId: number;
  participants: MatchParticipant[];
}

interface TimelineFrame {
  timestamp: number;
  participantFrames: Record<string, any>;
  events: any[];
}

interface MatchTimeline {
  frames: TimelineFrame[];
  frameInterval: number;
}

interface SummonerProfile {
  puuid: string;
  summonerId: string;
  accountId: string;
  name: string;
  profileIconId: number;
  summonerLevel: number;
}

// Payload von `app-storage-changed` (storage.rs StorageChange, camelCase);
// value null = Key entfernt, sourceId "backend" bei backend-eigenen Keys.
interface StorageChange {
  key: string;
  value: string | null;
  sourceId: string;
}

interface Recommendation {
  provider: string;
  championId: number;
  role: string;
  items: number[];
  runes: any;
  spells: number[];
  winRate?: number;
  pickRate?: number;
}

interface LoadingPlayer {
  team: number;
  slot: number;
  self: boolean;
  championId: number;
  name: string;
  bot?: boolean;
  tier?: string;
  division?: string;
  lp?: number;
  wins?: number;
  losses?: number;
  masteryPoints?: number;
  masteryLevel?: number;
  champGames?: number;
  champResultGames?: number;
  champWins?: number;
  champLosses?: number;
  champKdaGames?: number;
  recentGames?: number;
  recentResultGames?: number;
  recentWinRate?: number;
  recentResults?: Array<{ win: boolean; championId: number | null }>;
  champKda?: { k: number; d: number; a: number };
  mainRole?: string;
}

type RuntimeMode = 'RIFT' | 'ARAM' | 'MAYHEM' | 'ARENA' | 'UNKNOWN';
type RiftRole = 'TOP' | 'JUNGLE' | 'MID' | 'ADC' | 'SUPPORT';

interface RuntimeGameContext {
  championId: number | null;
  mode: RuntimeMode;
  modeVariant: string | null;
  gameMode: string | null;
  queueId: number | null;
  mapId: number | null;
  gameId: number | null;
  gamePatch: string | null;
  contextGeneration: number;
  role: RiftRole | null;
  position: RiftRole | null;
}

interface DraftPlayer {
  slot: number;
  isLocal: boolean;
  cellId?: number;
  championId?: number;
  championPickIntent?: number;
  championIdHovered?: number;
  spell1Id?: number;
  spell2Id?: number;
  assignedPosition: RiftRole | null;
  selectedPosition: RiftRole | null;
  rawAssignedPosition: string | null;
  rawSelectedPosition: string | null;
  rerollRemaining?: number;
  puuid?: string;
  gameName?: string;
}

interface ChampSelectSnapshot extends RuntimeGameContext {
  active: boolean;
  seq: number;
  name?: string | null;
  rawPosition?: string | null;
  myTeamCell?: number;
  allies: Array<{ championId: number; name: string | null; puuid: string | null }>;
  enemies: Array<{ championId: number; name: string | null }>;
  enemyPositions: Array<{ championId: number; name: string | null; position: RiftRole | null; rawPosition: string }>;
  myTeam: DraftPlayer[];
  theirTeam: DraftPlayer[];
  actions: Array<Record<string, unknown>>;
  bans?: Record<string, unknown> | null;
  timer?: Record<string, unknown> | null;
  benchEnabled?: boolean | null;
  benchChampions?: Array<{ championId: number }> | null;
}

interface ActiveLiveSnapshot extends RuntimeGameContext {
  inGame: true;
  // Lokale Sitzungsidentität; niemals als Riot-gameId verwenden.
  sessionKey: string;
  gameTime: number;
  mapTerrain: string | null;
  observedAtUnixMs: number | null;
  timerHistoryComplete: boolean;
  evidenceBinding: NativeOverlayEvidence | null;
  hud: {
    gameClientRectPx: { x: number; y: number; width: number; height: number };
    gameForeground: boolean;
    flipMinimap: boolean | null;
    minimapScaleMilli: number | null;
    globalScaleMilli: number | null;
  } | null;
  gold: number;
  champion: string;
  items: number[];
  inventory: Array<{ id: number; count: number }>;
  team: string;
  // allgamedata.gameData.mapNumber; unabhängig vom LCU-mapId (darf abweichen).
  mapNumber: number | null;
  players: Array<{
    champion: string; team: string; position: RiftRole | null; level: number; respawn: number; itemGold: number;
    // Stabiler Spielerkey der Sitzung: riotId, riotIdGameName, summonerName, sonst `${team}:${index}`.
    key: string;
    // Gleicher Treffer wie der bestehende active_player; bei mehrdeutiger Identität bei allen false.
    isMe: boolean;
    // rawChampionName ohne Präfix "game_character_displayname_"; sonst null.
    championKey: string | null;
    kills: number; deaths: number; assists: number;
    wardScore: number | null;
    // summonerSpells.summonerSpellOne/Two.rawDisplayName
    spells: [string | null, string | null];
    // null = Quelle fehlt/ungültig (unbekannt); [] = nachweislich leeres Inventar.
    items: Array<{ id: number; count: number; slot: number }> | null;
  }>;
  events: Array<{
    id: number | null; name: string; time: number; dragon: string; inhib: string; killerTeam: 'ORDER' | 'CHAOS' | null;
    // Team/Lane des betroffenen Gebäudes (nicht des Killers); beide gesetzt oder beide null.
    inhibTeam: 'ORDER' | 'CHAOS' | null;
    inhibLane: 'top' | 'mid' | 'bot' | null;
  }>;
  abilities: { Q: number; W: number; E: number; R: number; level: number };
}

type LiveSnapshot = ActiveLiveSnapshot | { inGame: false };

interface AugmentRating {
  metadataSchema: 3 | null;
  sourcePopulation: 'champion-mode' | 'mode' | null;
  status: 'loading' | 'available' | 'unavailable' | 'stale';
  label: string | null;
  // Numerische Blitz-Tier-ID derselben Quellrow; nie aus `label` abgeleitet.
  tierId: 1 | 2 | 3 | 4 | 5 | null;
  // Anbieteranteil 0..1 (keine Prozentzahl); nur Arena-Championpopulation, sonst null.
  pickRate: number | null;
  scale: string | null;
  provider: string | null;
  championId: number | null;
  mode: 'mayhem' | 'arena' | null;
  sourcePatch: string | null;
  scope: 'champion' | 'mode' | null;
  applicability: 'base-only' | null;
  modeVariant: string | null;
  sourceVariant: string | null;
  region: string | null;
  sourceUrl: string | null;
  dataVersion: string | null;
  evaluatedAtUnixSeconds: number | null;
  retrievedAtUnixSeconds: number | null;
  sourceGeneratedAtUnixSeconds: number | null;
  sourceMaxAgeSeconds: number | null;
  ttlSeconds: number | null;
}

interface ChampionAugmentTiers {
  metadataSchema: 3;
  sourcePopulation: 'champion-mode';
  source: 'blitz.gg';
  sourceUrl: string;
  mode: 'mayhem' | 'arena';
  modeVariant: null;
  sourceVariant: null;
  applicability: 'base-only';
  championId: number;
  championName: string;
  slug: string;
  scope: 'champion-base-only';
  sourcePatch: string | null;
  region: string | null;
  dataVersion: string;
  evaluatedAtUnixSeconds: number;
  retrievedAtUnixSeconds: number;
  sourceGeneratedAtUnixSeconds: number;
  sourceMaxAgeSeconds: number;
  ttlSeconds: number;
  scale: string[];
  coverage: 'published-subset';
  status: 'available';
  augments: AugmentTierEntry[];
}

interface AugmentTierEntry {
  id: number | null;
  name: string;
  tier: string | null;
  // Numerische Blitz-Tier-ID derselben Quellrow; nie aus `tier` abgeleitet.
  tierId: 1 | 2 | 3 | 4 | 5 | null;
  // Anbieteranteil 0..1 (keine Prozentzahl); nur Arena-Championpopulation, sonst null.
  pickRate: number | null;
  icon: string;
  description: string | null;
  topChampions: string[];
  provider: string;
  scope: string;
}

interface ModeAugmentTier {
  id: number;
  name: string;
  tier: string | null;
  icon: string;
  description: string | null;
  topChampions: string[];
  provider: string;
  scope: 'mode';
}

interface ModeAugmentSource {
  source: string;
  sourceUrl: string;
  sourcePatch: string | null;
  region: string | null;
  mode: 'mayhem' | 'arena';
  modeVariant: null;
  sourceVariant: null;
  metadataSchema: 2;
  championId: null;
  scope: 'mode';
  scale: string[];
  dataVersion: string;
  evaluatedAtUnixSeconds: number;
  ttlSeconds: number;
  coverage: 'published-subset';
}

interface AugmentPoolStatus {
  ready: boolean;
  cached: boolean;
  stale: boolean;
  error: string | null;
}

interface MayhemTierSnapshot {
  updated: number;
  aramUpdated: number;
  arenaUpdated: number;
  aram: ModeAugmentTier[];
  arena: ModeAugmentTier[];
  metadata: { aram?: ModeAugmentSource; arena?: ModeAugmentSource };
  status: { aram: AugmentPoolStatus; arena: AugmentPoolStatus };
}

interface AugmentSelectionSnapshot {
  schemaVersion: number;
  generation: number;
  revision: number;
  matchSessionId: string | null;
  offerId: string | null;
  offerRevision: number;
  ratingRevision: number;
  mode: 'mayhem' | 'arena' | null;
  queueId: number | null;
  modeVariant: string | null;
  gamePatch: string | null;
  championId: number | null;
  championName: string | null;
  phase: 'idle' | 'pending_visible' | 'pending_hidden' | 'resolved' | 'unknown';
  dialogVisibility: 'visible' | 'hidden' | 'unknown';
  observationSequence: number;
  freshnessAgeMs: number | null;
  visibilityAgeMs: number | null;
  identityAgeMs: number | null;
  evidenceTtlMs: number;
  gameForeground: boolean;
  gameMinimized: boolean;
  geometry: {
    captureWidthPx: number;
    captureHeightPx: number;
    gameClientRectPx: { x: number; y: number; width: number; height: number };
    coordinateSpace: string;
    scaleMilli: number;
  } | null;
  choices: Array<{
    slot: number;
    key: string;
    rawSourceKey: string | null;
    localizedName: string;
    rarity: string | null;
    actionKind: 'new' | 'upgrade' | 'replace' | 'unknown';
    currentLevel: number | null;
    offeredLevel: number | null;
    cardRectPx: { x: number; y: number; width: number; height: number } | null;
    identityConfidence: number;
    rating: AugmentRating | null;
  }>;
  uncertaintyReason: string | null;
}

// Backend: src-tauri/src/relic_tracker.rs (Event `relic-timers`). Immer vier
// Relikte in Reihenfolge heal:1..4; Default revision 0/off/session null.
interface RelicTimersSnapshot {
  schemaVersion: 1;
  sessionKey: string | null;
  revision: number;
  status: 'off' | 'waiting' | 'needs_calibration' | 'tracking' | 'unavailable';
  reason: string | null;
  relics: Array<{
    id: 'heal:1' | 'heal:2' | 'heal:3' | 'heal:4';
    state: 'present' | 'absent' | 'unknown';
    pickupGameTime: number | null;
    nextSpawnGameTime: number | null;
    assumption: 'wiki-beam-2.5s' | null;
  }>;
  observedAtUnixMs: number | null;
}

// get_jungle_route (jungle_route.rs, T3.1): statische Blitz-junglePaths-Empfehlung.
// unavailable trägt stets steps=[]; fetchedAtUnixMs ist der letzte erfolgreiche Abruf.
interface JungleRouteResponse {
  status: 'ok' | 'unavailable';
  source: 'blitz-junglePaths';
  fetchedAtUnixMs: number | null;
  steps: Array<{ campId: number; expectedTime: number }>;
}

interface LoadingScreenSnapshot {
  active: boolean;
  generation: number;
  revision: number;
  lifecycle: 'idle' | 'armed' | 'awaitTarget' | 'loading' | 'reconnecting' | 'started' | 'ended';
  presentation: 'hidden' | 'visible' | 'loadingSuppressed';
  reason: 'disabled' | 'liveOnly' | 'alreadyStarted' | 'unsupportedLayout' | 'awaitTarget'
    | 'notForeground' | 'identityPending' | 'rosterPending' | 'reconnecting' | 'sessionEnded' | null;
  mode: string | null;
  mapId: number | null;
  players: LoadingPlayer[];
}

interface Synergy {
  championId: number;
  winRate: number;
  games: number;
}

interface ChampionTrend {
  championId: number;
  winRate: number;
  pickRate: number;
  banRate: number;
  tier: string;
}

interface TierListEntry {
  championId: number;
  tier: string;
  role: string;
}

interface ProBuild {
  player: string;
  championId: number;
  items: number[];
  runes: any;
  spells: number[];
  matchId: string;
  timestamp: number;
}

interface UpdateInfo {
  version: string;
  releaseUrl: string;
  releaseNotes: string;
  isNewer: boolean;
}

interface ChampionMeta {
  championId: string;
  name: string;
  title: string;
  roles: string[];
  difficulty: number;
  stats: Record<string, number>;
}

// ============================================================================
// Tauri Command Type Declarations
// ============================================================================

declare module '@tauri-apps/api/core' {
  // Main window and overlay commands
  function invoke(cmd: 'set_overlay_move_mode', args: { enable: boolean }): Promise<void>;
  function invoke(cmd: 'preview_overlay', args: { show: boolean }): Promise<void>;
  function invoke(cmd: 'get_overlay_control'): Promise<OverlayControlSnapshot>;
  function invoke(cmd: 'set_overlay_control', args: { enabled: boolean }): Promise<OverlayControlSnapshot>;
  function invoke(cmd: 'get_jungle_tracker_snapshot'): Promise<JungleTrackerSnapshot>;
  function invoke(cmd: 'set_jungle_tracker_config', args: { config: JungleTrackerConfig }): Promise<JungleTrackerSnapshot>;
  function invoke(cmd: 'detect_jungle_tracker_calibration'): Promise<JungleCalibrationProposal>;
  function invoke(cmd: 'get_relic_timers_snapshot'): Promise<RelicTimersSnapshot>;
  // Persistiert backend-eigen `relicTracker_v1` = {"enabled":bool}; Speicherfehler rejected.
  function invoke(cmd: 'set_relic_tracker_enabled', args: { enabled: boolean }): Promise<RelicTimersSnapshot>;
  // Einziger Aufrufer ist ui/overlay.js (JungleRoute-Controller); kein Event.
  function invoke(cmd: 'get_jungle_route', args: { championKey: string; side: 'blue' | 'red' }): Promise<JungleRouteResponse>;
  
  // Loadscreen commands
  function invoke(cmd: 'set_loadscreen_enabled', args: { enable: boolean }): Promise<void>;
  function invoke(cmd: 'get_loadscreen_enabled'): Promise<boolean>;
  function invoke(cmd: 'set_loadscreen_live_enabled', args: { enable: boolean }): Promise<void>;
  function invoke(cmd: 'get_loadscreen_live_enabled'): Promise<boolean>;
  function invoke(cmd: 'get_loadscreen_live_only_enabled'): Promise<boolean>;
  function invoke(cmd: 'set_loadscreen_live_only_enabled', args: { enable: boolean }): Promise<void>;
  
  // WindowMode: 0=Fullscreen, 1=Windowed, 2=Borderless; fehlender Wert lehnt ab.
  function invoke(cmd: 'check_game_config'): Promise<boolean>;
  function invoke(cmd: 'get_game_window_mode'): Promise<0 | 1 | 2>;
  function invoke(cmd: 'set_borderless_windowed'): Promise<boolean>;
  function invoke(cmd: 'restore_game_config'): Promise<void>;
  
  // Runtime state commands
  function invoke(cmd: 'get_native_overlay_status'): Promise<NativeOverlayStatus>;
  function invoke(cmd: 'publish_native_overlay_minimap', args: { frame: NativeMinimapFrame }): Promise<void>;
  function invoke(cmd: 'replay_runtime_snapshot'): Promise<void>;
  function invoke(cmd: 'fetch_champion_augment_tiers', args: { championId: number; mode: 'mayhem' | 'aram-mayhem' | 'arena'; modeVariant?: string | null }): Promise<ChampionAugmentTiers>;
  function invoke(cmd: 'get_augment_selection_snapshot'): Promise<AugmentSelectionSnapshot>;
  function invoke(cmd: 'set_augment_overlay_enabled', args: { enabled: boolean }): Promise<void>;
  
  // Game watcher commands
  function invoke(cmd: 'get_profile'): Promise<SummonerProfile | null>;
  function invoke(cmd: 'get_match_detail', args: { gameId: number }): Promise<MatchDetail | null>;
  function invoke(cmd: 'get_match_timeline', args: { gameId: number }): Promise<MatchTimeline | null>;
  function invoke(cmd: 'search_summoner', args: { query: string }): Promise<any | null>;
  function invoke(cmd: 'get_profile_for', args: { puuid: string }): Promise<SummonerProfile | null>;
  function invoke(cmd: 'import_runes', args: { runePageId: number }): Promise<void>;
  function invoke(cmd: 'import_spells', args: { spell1: number; spell2: number }): Promise<void>;
  
  // Match history commands
  function invoke(cmd: 'sync_match_history'): Promise<any>;
  function invoke(cmd: 'get_match_history', args: { limit?: number; offset?: number }): Promise<any>;
  function invoke(cmd: 'get_match_details', args: { gameId: number }): Promise<any>;
  
  // Recommendations commands
  function invoke(cmd: 'fetch_recommendations', args: { 
    championId: number;
    position: string;
    slug: string;
    tier?: string;
    region?: string;
    modeVariant?: string | null;
  }): Promise<any>;
  function invoke(cmd: 'fetch_synergies', args: { slug?: string; position?: string; championId?: number; tier?: string; region?: string }): Promise<any>;
  function invoke(cmd: 'fetch_champion_trends', args: { slug?: string; championId?: number; position?: string; role?: string; tier?: string; region?: string }): Promise<any>;
  function invoke(cmd: 'fetch_tier_list', args: { queue?: string; role?: string; tier?: string; region?: string; patch?: string }): Promise<any>;
  function invoke(cmd: 'fetch_probuilds', args: { slug?: string; championId: number }): Promise<any>;
  function invoke(cmd: 'fetch_mayhem_augments', args?: { slug?: string; championId?: number }): Promise<any>;
  
  // Draft intel command
  function invoke(cmd: 'get_draft_intel'): Promise<DraftIntel | null>;
  
  // Pick advisor command (Phase 4)
  function invoke(cmd: 'get_pick_suggestions', args: { enemyIds: number[]; position?: string | null; tier?: string; region?: string }): Promise<{ suggestions: Array<{ championId: number; name?: string; score: number; ownWinRate?: number; ownGames: number; ownWins: number | null; metaWinRate?: number; heuristic: string }>; enemyKnown: boolean; poolSize: number }>;
  
  // Mayhem commands
  function invoke(cmd: 'get_mayhem_tiers'): Promise<MayhemTierSnapshot>;
  
  // Riot API commands (Phase 2)
  function invoke(cmd: 'riot_api_status'): Promise<{ valid: boolean; puuid?: string; gameName?: string; tagLine?: string; error?: string } | null>;
  function invoke(cmd: 'riot_backfill', args: { region: string; count?: number }): Promise<{ synced: number; total: number; stoppedAt: number; error?: string }>;
  function invoke(cmd: 'get_match_v5_timeline', args: { gameId: number }): Promise<{ participants: Record<string, { gold: Array<{ t: number; g: number }>; events: Array<{ t: number; type: string; killerId?: number; victimId?: number; assists?: number[] }> } }> | null>;
  
  // Update commands
  function invoke(cmd: 'check_update'): Promise<UpdateInfo | null>;
  function invoke(cmd: 'open_release', args: { url: string }): Promise<void>;
  
  // Storage commands
  function invoke(cmd: 'storage_initialize'): Promise<void>;
  function invoke(cmd: 'storage_set', args: { key: string; value: any }): Promise<void>;
  function invoke(cmd: 'storage_remove', args: { key: string }): Promise<void>;
  function invoke(cmd: 'export_settings'): Promise<string>;
  function invoke(cmd: 'import_settings', args: { jsonStr: string; mode: 'merge' | 'replace' }): Promise<{ imported: number; mode: string }>;
  
  // Meta commands
  function invoke(cmd: 'fetch_champion_meta', args: { championId: string }): Promise<ChampionMeta>;
  
  // Generic fallback for any untyped commands
  function invoke<T = any>(cmd: string, args?: Record<string, any>): Promise<T>;
}

// ============================================================================
// Event Types
// ============================================================================

declare module '@tauri-apps/api/event' {
  export interface EventCallback<T = any> {
    (event: { payload: T }): void;
  }
  
  // LCU Status Events
  export function listen(
    event: 'status',
    handler: EventCallback<{ source: string; state: any }>
  ): Promise<UnlistenFn>;
  
  // Gameflow Events
  export function listen(event: 'gameflow', handler: EventCallback<any>): Promise<UnlistenFn>;
  
  // Locale Events
  export function listen(event: 'locale', handler: EventCallback<string>): Promise<UnlistenFn>;
  
  // Summoner Events
  export function listen(event: 'summoner', handler: EventCallback<SummonerProfile>): Promise<UnlistenFn>;
  
  // Champion Select Events
  export function listen(event: 'champ-select', handler: EventCallback<ChampSelectSnapshot>): Promise<UnlistenFn>;
  export function listen(event: 'live', handler: EventCallback<LiveSnapshot>): Promise<UnlistenFn>;
  export function listen(event: 'overlay-control', handler: EventCallback<OverlayControlSnapshot>): Promise<UnlistenFn>;
  export function listen(event: 'jungle-tracker', handler: EventCallback<JungleTrackerSnapshot>): Promise<UnlistenFn>;
  export function listen(event: 'relic-timers', handler: EventCallback<RelicTimersSnapshot>): Promise<UnlistenFn>;
  export function listen(event: 'native-overlay-status', handler: EventCallback<NativeOverlayStatus>): Promise<UnlistenFn>;
  export function listen(event: 'augment-selection', handler: EventCallback<AugmentSelectionSnapshot>): Promise<UnlistenFn>;
  export function listen(event: 'mayhem-tiers', handler: EventCallback<MayhemTierSnapshot>): Promise<UnlistenFn>;
  
  export function listen(event: 'loading-screen', handler: EventCallback<LoadingScreenSnapshot>): Promise<UnlistenFn>;

  // Move Mode Events
  export function listen(
    event: 'move-mode',
    handler: EventCallback<{ on: boolean }>
  ): Promise<UnlistenFn>;
  
  // Key Events (src-tauri/src/hold_keys.rs)
  export function listen(
    event: 'global-key',
    handler: EventCallback<{ key: string; down: boolean }>
  ): Promise<UnlistenFn>;
  
  // Storage Events (src-tauri/src/storage.rs; auch backend-eigene Keys wie relicTracker_v1)
  export function listen(event: 'app-storage-changed', handler: EventCallback<StorageChange>): Promise<UnlistenFn>;
  
  // Generic event listener
  export function listen<T = any>(event: string, handler: EventCallback<T>): Promise<UnlistenFn>;
  
  export type UnlistenFn = () => void;
}

export {};
