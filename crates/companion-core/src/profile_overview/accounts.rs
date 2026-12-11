//! The account bookkeeping of the profile tab: the own account, the
//! favorites, the recently seen accounts and the per-account profile
//! snapshots (ui/profile-view.js:21-246). The storage keys are shared with
//! the old UI and the stored JSON stays byte-equal to what it writes, so both
//! windows can read each other's data.
//!
//! The storage behind the helpers is the [`StringStore`] seam; the clock
//! arrives as an argument (`Date.now()` in the JS).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::prefs::keys as PrefKeys;
use crate::prefs::PrefStore;
use crate::profile_overview::{js_trim, lenient, valid_puuid, valid_puuid_value, AccountIdentity};

/// The cap of the recently seen list; older accounts lose their snapshot.
const MAX_RECENT_PROFILE_ACCOUNTS: usize = 12;
/// A snapshot above this many UTF-16 units is not stored (the SQLite store
/// caps single values); the account stays in the recents list.
const MAX_CACHED_PROFILE_UNITS: usize = 900_000;

/// The read side of the raw string storage of the window (`AppStorage`): the
/// synchronous mirror. Components read through this seam so a render never
/// writes.
pub trait StringRead {
    fn get(&self, key: &str) -> Option<String>;
}

/// The raw string storage of the window: reads see the synchronous mirror,
/// writes go out as `storage_set`/`storage_remove`.
pub trait StringStore: StringRead {
    fn set(&mut self, key: &str, value: &str);
    fn remove(&mut self, key: &str);
}

impl StringRead for PrefStore {
    fn get(&self, key: &str) -> Option<String> {
        PrefStore::get(self, key).map(str::to_owned)
    }
}

fn read_array(store: &impl StringRead, key: &str) -> Vec<Value> {
    store
        .get(key)
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| match value {
            Value::Array(rows) => Some(rows),
            _ => None,
        })
        .unwrap_or_default()
}

/// The rows with a valid puuid, first occurrence of each puuid kept.
fn valid_unique_puuid_rows(rows: Vec<Value>) -> Vec<Value> {
    let mut seen = Vec::new();
    rows.into_iter()
        .filter(|row| {
            let Some(id) = row.get("puuid").and_then(valid_puuid_value) else {
                return false;
            };
            if seen.contains(&id) {
                return false;
            }
            seen.push(id);
            true
        })
        .collect()
}

fn write_json<T: Serialize>(store: &mut impl StringStore, key: &str, value: &T) {
    let raw = serde_json::to_string(value).expect("account rows serialize");
    store.set(key, &raw);
}

/// `profile_own_account_v1`: the last own account the client reported. It
/// outlives the client, so the profile tab can restore the own snapshot while
/// the client is closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnAccount {
    pub puuid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_icon_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i64>,
}

impl OwnAccount {
    /// The stored form of an identity whose puuid was already validated.
    fn from_identity(puuid: String, identity: &AccountIdentity) -> Self {
        Self {
            puuid,
            game_name: identity.game_name.clone(),
            tag_line: identity.tag_line.clone(),
            profile_icon_id: identity.profile_icon_id,
            level: identity.level,
        }
    }
}

/// `ownProfileAccount`: the stored account, only with a valid puuid.
pub fn own_account(store: &impl StringRead) -> Option<OwnAccount> {
    let value =
        serde_json::from_str::<Value>(&store.get(PrefKeys::PROFILE_OWN_ACCOUNT_V1)?).ok()?;
    valid_puuid_value(value.get("puuid")?)?;
    serde_json::from_value(value).ok()
}

/// `rememberOwnProfile`: stores the identity fields of the own account.
pub fn remember_own_profile(store: &mut impl StringStore, identity: &AccountIdentity) {
    let Some(puuid) = identity.puuid.as_deref().and_then(valid_puuid) else {
        return;
    };
    let account = OwnAccount::from_identity(puuid, identity);
    write_json(store, PrefKeys::PROFILE_OWN_ACCOUNT_V1, &account);
}

/// One favorite of `profile_favorites_v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteAccount {
    pub puuid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_icon_id: Option<i64>,
}

impl FavoriteAccount {
    /// The stored form of an identity whose puuid was already validated.
    fn from_identity(puuid: String, identity: &AccountIdentity) -> Self {
        Self {
            puuid,
            game_name: identity.game_name.clone(),
            tag_line: identity.tag_line.clone(),
            profile_icon_id: identity.profile_icon_id,
        }
    }
}

/// `favoriteProfileAccounts`: the stored rows with a valid, unique puuid.
pub fn favorite_accounts(store: &impl StringRead) -> Vec<FavoriteAccount> {
    valid_unique_puuid_rows(read_array(store, PrefKeys::PROFILE_FAVORITES_V1))
        .into_iter()
        .filter_map(|row| serde_json::from_value(row).ok())
        .collect()
}

/// `isFavoriteProfile`.
pub fn is_favorite(rows: &[FavoriteAccount], puuid: &str) -> bool {
    rows.iter().any(|row| row.puuid == puuid)
}

/// `setProfileFavorite`: adds the account at the end of the list or removes
/// it. An identity without a valid puuid changes nothing.
pub fn set_profile_favorite(
    store: &mut impl StringStore,
    identity: &AccountIdentity,
    favorite: bool,
) {
    let Some(puuid) = identity.puuid.as_deref().and_then(valid_puuid) else {
        return;
    };
    let mut rows: Vec<FavoriteAccount> = favorite_accounts(store)
        .into_iter()
        .filter(|row| row.puuid != puuid)
        .collect();
    if favorite {
        rows.push(FavoriteAccount::from_identity(puuid, identity));
    }
    write_json(store, PrefKeys::PROFILE_FAVORITES_V1, &rows);
}

/// One entry of `profile_recent_accounts_v1`. `profileIconId` and `cachedAt`
/// are always written (`null` when unknown), like the JS object literal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentAccount {
    pub puuid: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub game_name: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub tag_line: String,
    #[serde(default)]
    pub profile_icon_id: Option<i64>,
    #[serde(default)]
    pub last_seen_at: i64,
    #[serde(default)]
    pub cached_at: Option<i64>,
}

/// `recentProfileAccounts`: valid, unique accounts, at most 12.
pub fn recent_accounts(store: &impl StringRead) -> Vec<RecentAccount> {
    valid_unique_puuid_rows(read_array(store, PrefKeys::PROFILE_RECENT_ACCOUNTS_V1))
        .into_iter()
        .filter_map(|row| serde_json::from_value(row).ok())
        .take(MAX_RECENT_PROFILE_ACCOUNTS)
        .collect()
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty())
}

/// `rememberProfileAccount`: moves the account to the front of the recents
/// list, carrying what an earlier visit knew. The PUUID prevents wrong merges
/// after a Riot ID change. The list is LRU-capped; an evicted account loses
/// its snapshot unless it is a favorite or the own account.
pub fn remember_profile_account(
    store: &mut impl StringStore,
    identity: &AccountIdentity,
    cached_at: Option<i64>,
    now: i64,
) -> Option<RecentAccount> {
    let puuid = identity.puuid.as_deref().and_then(valid_puuid)?;
    let recents = recent_accounts(store);
    let previous = recents.iter().find(|account| account.puuid == puuid);
    let game_name = non_empty(identity.game_name.as_deref())
        .or_else(|| previous.and_then(|p| non_empty(Some(&p.game_name))))
        .unwrap_or_default();
    let tag_line = non_empty(identity.tag_line.as_deref())
        .or_else(|| previous.and_then(|p| non_empty(Some(&p.tag_line))))
        .unwrap_or_default();
    let tag_line = js_trim(tag_line);
    let account = RecentAccount {
        game_name: js_trim(game_name).to_owned(),
        tag_line: tag_line.strip_prefix('#').unwrap_or(tag_line).to_owned(),
        profile_icon_id: identity
            .profile_icon_id
            .or_else(|| previous.and_then(|p| p.profile_icon_id)),
        last_seen_at: now,
        cached_at: cached_at.or_else(|| previous.and_then(|p| p.cached_at)),
        puuid: puuid.clone(),
    };
    let mut accounts = vec![account.clone()];
    accounts.extend(recents.into_iter().filter(|item| item.puuid != puuid));
    let evicted: Vec<RecentAccount> =
        accounts.split_off(accounts.len().min(MAX_RECENT_PROFILE_ACCOUNTS));
    write_json(store, PrefKeys::PROFILE_RECENT_ACCOUNTS_V1, &accounts);
    for removed in evicted {
        // Favorites and the own identity outlive the recents list.
        let favorite = is_favorite(&favorite_accounts(store), &removed.puuid);
        let own = own_account(store).is_some_and(|own| own.puuid == removed.puuid);
        if !favorite && !own {
            store.remove(&PrefKeys::profile_cache(&removed.puuid));
        }
    }
    Some(account)
}

/// `forgetProfileAccount`: drops the account from the recents list together
/// with its snapshot.
pub fn forget_profile_account(store: &mut impl StringStore, puuid: &str) {
    let Some(valid) = valid_puuid(puuid) else {
        return;
    };
    let rest: Vec<RecentAccount> = recent_accounts(store)
        .into_iter()
        .filter(|account| account.puuid != valid)
        .collect();
    write_json(store, PrefKeys::PROFILE_RECENT_ACCOUNTS_V1, &rest);
    store.remove(&PrefKeys::profile_cache(&valid));
}

/// `cacheProfile`: stores the profile as `{...data, puuid, cachedAt}` and
/// remembers the account with the snapshot time. An oversized snapshot is not
/// stored partially; the account stays in the recents list and can be reopened
/// live. Returns whether a snapshot was written.
pub fn cache_profile(store: &mut impl StringStore, data: &Value, now: i64) -> bool {
    let Some(puuid) = data.get("puuid").and_then(valid_puuid_value) else {
        return false;
    };
    let identity = AccountIdentity::from_value(data);
    let mut snapshot = match data {
        Value::Object(map) => map.clone(),
        _ => return false,
    };
    snapshot.insert("puuid".to_owned(), Value::String(puuid.clone()));
    snapshot.insert("cachedAt".to_owned(), Value::from(now));
    let serialized =
        serde_json::to_string(&Value::Object(snapshot)).expect("a JSON object serializes");
    if crate::js_value::utf16_len(&serialized) > MAX_CACHED_PROFILE_UNITS {
        remember_profile_account(store, &identity, None, now);
        return false;
    }
    store.set(&PrefKeys::profile_cache(&puuid), &serialized);
    remember_profile_account(store, &identity, Some(now), now);
    true
}

/// `getCachedProfile`: the stored snapshot of the account, only when it
/// really belongs to that puuid.
pub fn cached_profile(store: &impl StringRead, puuid: &str) -> Option<Value> {
    let profile =
        serde_json::from_str::<Value>(&store.get(&PrefKeys::profile_cache(puuid))?).ok()?;
    (profile.get("puuid").and_then(valid_puuid_value).as_deref() == Some(puuid)).then_some(profile)
}
