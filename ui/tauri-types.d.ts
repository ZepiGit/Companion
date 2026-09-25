/**
 * TypeScript type definitions for Tauri commands
 * Auto-generated from src-tauri/src/main.rs and related modules
 */

// ============================================================================
// Complex Return Types
// ============================================================================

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

interface StorageChange {
  key: string;
  value: any;
  timestamp: number;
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
  champGames?: number;
  champWins?: number;
  recentGames?: number;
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
  gold: number;
  champion: string;
  items: number[];
  inventory: Array<{ id: number; count: number }>;
  team: string;
  players: Array<{ champion: string; team: string; position: RiftRole | null; level: number; respawn: number; itemGold: number }>;
  events: Array<{ name: string; time: number; dragon: string; inhib: string }>;
  abilities: { Q: number; W: number; E: number; R: number; level: number };
}

type LiveSnapshot = ActiveLiveSnapshot | { inGame: false };

interface AugmentRating {
  status: 'loading' | 'available' | 'unavailable' | 'stale';
  label: string | null;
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
  ttlSeconds: number | null;
}

interface ChampionAugmentTiers {
  source: 'blitz.gg';
  sourceUrl: string;
  mode: 'mayhem' | 'arena';
  modeVariant: string;
  championId: number;
  championName: string;
  slug: string;
  scope: 'champion-base-only';
  sourcePatch: string | null;
  region: string | null;
  dataVersion: string;
  evaluatedAtUnixSeconds: number;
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

interface LoadingScreenSnapshot {
  active: boolean;
  generation: number;
  revision: number;
  mode?: string | null;
  mapId?: number | null;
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
  
  // Loadscreen commands
  function invoke(cmd: 'set_loadscreen_enabled', args: { enable: boolean }): Promise<void>;
  function invoke(cmd: 'get_loadscreen_enabled'): Promise<boolean>;
  function invoke(cmd: 'set_loadscreen_live_enabled', args: { enable: boolean }): Promise<void>;
  function invoke(cmd: 'get_loadscreen_live_enabled'): Promise<boolean>;
  function invoke(cmd: 'get_loadscreen_live_only_enabled'): Promise<boolean>;
  function invoke(cmd: 'set_loadscreen_live_only_enabled', args: { enable: boolean }): Promise<void>;
  
  // Game config commands
  function invoke(cmd: 'check_game_config'): Promise<boolean>;
  function invoke(cmd: 'get_game_window_mode'): Promise<0 | 1 | 2>;
  function invoke(cmd: 'set_borderless_windowed'): Promise<boolean>;
  function invoke(cmd: 'restore_game_config'): Promise<void>;
  
  // Runtime state commands
  function invoke(cmd: 'replay_runtime_snapshot'): Promise<void>;
  function invoke(cmd: 'fetch_champion_augment_tiers', args: { championId: number; mode: 'mayhem' | 'aram-mayhem' | 'arena'; modeVariant: string | null }): Promise<ChampionAugmentTiers>;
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
  export function listen(event: 'augment-selection', handler: EventCallback<AugmentSelectionSnapshot>): Promise<UnlistenFn>;
  export function listen(event: 'mayhem-tiers', handler: EventCallback<MayhemTierSnapshot>): Promise<UnlistenFn>;
  
  export function listen(event: 'loading-screen', handler: EventCallback<LoadingScreenSnapshot>): Promise<UnlistenFn>;

  // Move Mode Events
  export function listen(
    event: 'move-mode',
    handler: EventCallback<{ on: boolean }>
  ): Promise<UnlistenFn>;
  
  // Key Events
  export function listen(
    event: 'key-edge',
    handler: EventCallback<{ key: string; down: boolean }>
  ): Promise<UnlistenFn>;
  
  // Storage Events
  export function listen(event: 'storage-change', handler: EventCallback<StorageChange>): Promise<UnlistenFn>;
  
  // Generic event listener
  export function listen<T = any>(event: string, handler: EventCallback<T>): Promise<UnlistenFn>;
  
  export type UnlistenFn = () => void;
}

export {};
