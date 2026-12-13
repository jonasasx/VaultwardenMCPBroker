//! Sync, exact-name lookup and lazy decryption of item fields.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use serde::Deserialize;
use zeroize::Zeroizing;

use crate::client::Client;
use crate::encstring;
use crate::error::{Error, Result};
use crate::secret::{KeyCell, Secret};
use crate::session::{ApiCipher, Session, SyncStats, VaultData};
use crate::totp::totp;

/// Bitwarden cipher type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemType {
    /// Login (1).
    Login,
    /// Secure note (2).
    Note,
    /// Card (3).
    Card,
    /// Identity (4).
    Identity,
    /// SSH key (5).
    SshKey,
    /// Any other id.
    Other(i64),
}

impl ItemType {
    fn from_id(n: i64) -> Self {
        match n {
            1 => ItemType::Login,
            2 => ItemType::Note,
            3 => ItemType::Card,
            4 => ItemType::Identity,
            5 => ItemType::SshKey,
            n => ItemType::Other(n),
        }
    }
}

/// Identifies an item and carries the metadata needed to bind a secret to a host. Holds no secret values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRef {
    /// Item id (UUID).
    pub id: String,
    /// Cipher type.
    pub kind: ItemType,
    /// Organization id; `None` for personal items.
    pub org_id: Option<String>,
    /// Login URIs, decrypted.
    pub uris: Vec<String>,
}

impl ItemRef {
    /// The host (with the port, if the URI has one), lower-cased, of each URI that has an authority.
    #[must_use]
    pub fn hosts(&self) -> Vec<String> {
        self.uris.iter().filter_map(|u| uri_host(u)).collect()
    }
}

/// Host of `scheme://[user@]host[:port]/...`, like Go's `url.Parse(...).Host`; `None` without an authority.
fn uri_host(raw: &str) -> Option<String> {
    let (scheme, rest) = raw.split_once(':')?;
    let mut sc = scheme.chars();
    if !sc.next()?.is_ascii_alphabetic()
        || !sc.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(host.to_lowercase())
}

#[derive(Deserialize)]
struct SyncResponse {
    profile: SyncProfile,
    #[serde(default)]
    ciphers: Option<Vec<ApiCipher>>,
}

#[derive(Deserialize)]
struct SyncProfile {
    #[serde(default)]
    organizations: Option<Vec<SyncOrg>>,
}

#[derive(Deserialize)]
struct SyncOrg {
    id: String,
    #[serde(default)]
    key: Option<String>,
}

const CUSTOM_PREFIX: &str = "field:";

impl Client {
    /// Downloads the vault (ciphertext only) and decrypts organization keys. Item names and values stay
    /// encrypted in memory until they are asked for. A failed sync keeps the previous data.
    ///
    /// # Errors
    /// [`Error::Locked`], [`Error::AuthFailed`] (refresh refused), [`Error::Server`], [`Error::Decrypt`].
    pub async fn sync(&self) -> Result<()> {
        let s = self.session()?;
        let resp: SyncResponse = self
            .api_get(&s, "sync", "/sync?excludeDomains=true")
            .await?;

        let (user_key, enc_priv) = {
            let d = s.data();
            (d.user_key.clone(), d.enc_priv_key.clone())
        };
        let mut org_keys: HashMap<String, Arc<KeyCell>> = HashMap::new();
        let orgs = resp.profile.organizations.unwrap_or_default();
        if !orgs.is_empty()
            && !enc_priv.is_empty()
            && let Some(uk) = user_key.as_ref()
        {
            let mut rsa = None;
            for o in &orgs {
                let Some(k) = o.key.as_deref().filter(|k| !k.is_empty()) else {
                    continue;
                };
                if rsa.is_none() {
                    let ukb = uk.bytes().ok_or(Error::Locked)?;
                    let der = encstring::decrypt(&ukb, &enc_priv)?;
                    rsa = Some(encstring::parse_rsa_key(&der)?);
                }
                if let Some(key) = rsa.as_ref() {
                    let plain = encstring::decrypt_rsa(key, k)?;
                    org_keys.insert(o.id.clone(), Arc::new(KeyCell::new(plain.to_vec())));
                }
            }
        }
        let wipe_all = |m: &HashMap<String, Arc<KeyCell>>| m.values().for_each(|k| k.wipe());

        let mut stats = SyncStats {
            organizations: org_keys.len(),
            ..SyncStats::default()
        };
        let mut list = Vec::new();
        let mut by_id = HashMap::new();
        for ci in resp.ciphers.unwrap_or_default() {
            if ci.deleted_date.as_deref().is_some_and(|d| !d.is_empty()) {
                continue;
            }
            if let Some(org) = ci.organization_id.as_deref().filter(|o| !o.is_empty())
                && !org_keys.contains_key(org)
            {
                stats.skipped += 1;
                continue;
            }
            by_id.insert(ci.id.clone(), list.len());
            list.push(ci);
        }
        stats.items = list.len();

        let mut d = s.data_mut();
        if d.dead || !self.is_current(&s) || d.user_key.is_none() {
            drop(d);
            wipe_all(&org_keys);
            return Err(Error::Locked); // locked or re-unlocked while the request was running
        }
        for (_, k) in d.org_keys.drain() {
            k.wipe();
        }
        d.org_keys = org_keys;
        d.ciphers = list;
        d.by_id = by_id;
        d.synced = true;
        d.stats = stats;
        Ok(())
    }

    /// Numbers of the last [`Client::sync`]; zeros when locked.
    #[must_use]
    pub fn stats(&self) -> SyncStats {
        self.session().map(|s| s.data().stats).unwrap_or_default()
    }

    /// Items whose decrypted name equals `name` byte for byte (deleted items excluded). Names are decrypted one
    /// at a time and not retained.
    ///
    /// # Errors
    /// [`Error::Locked`], [`Error::NotSynced`], [`Error::NotFound`] when nothing matches.
    pub fn find_exact(&self, name: &str) -> Result<Vec<ItemRef>> {
        let s = self.session()?;
        let d = s.data();
        if d.dead {
            return Err(Error::Locked);
        }
        if !d.synced {
            return Err(Error::NotSynced);
        }
        let mut out = Vec::new();
        for ci in &d.ciphers {
            let Ok(container) = container_key(&d, ci) else {
                continue;
            };
            let Ok(item_key) = ItemKey::open(&container, ci) else {
                continue;
            };
            let key = item_key.bytes();
            let matches = match decrypt_opt(key, ci.name.as_deref()) {
                Ok(Some(n)) => n.as_slice() == name.as_bytes(),
                _ => false,
            };
            if !matches {
                continue;
            }
            let mut uris = Vec::new();
            if let Some(l) = &ci.login {
                for u in l.uris.iter().flatten() {
                    if let Ok(Some(v)) = decrypt_opt(key, u.uri.as_deref())
                        && !v.is_empty()
                        && let Ok(t) = String::from_utf8(v.to_vec())
                    {
                        uris.push(t);
                    }
                }
            }
            out.push(ItemRef {
                id: ci.id.clone(),
                kind: ItemType::from_id(ci.kind),
                org_id: ci.organization_id.clone().filter(|o| !o.is_empty()),
                uris,
            });
        }
        if out.is_empty() {
            Err(Error::NotFound)
        } else {
            Ok(out)
        }
    }

    /// [`Client::find_exact`] that insists on a single match.
    ///
    /// # Errors
    /// [`Error::Ambiguous`] for more than one match, plus the errors of `find_exact`.
    pub fn find_one(&self, name: &str) -> Result<ItemRef> {
        let mut refs = self.find_exact(name)?;
        if refs.len() > 1 {
            return Err(Error::Ambiguous);
        }
        refs.pop().ok_or(Error::NotFound)
    }

    /// Finds the single item with this exact name and returns the field.
    ///
    /// # Errors
    /// See [`Client::find_one`] and [`Client::resolve`].
    pub fn resolve_name(&self, name: &str, field: &str) -> Result<(Secret, ItemRef)> {
        let r = self.find_one(name)?;
        let v = self.resolve(&r, field)?;
        Ok((v, r))
    }

    /// Decrypts one field of the item. Fields: `password`, `username` (alias `login`), `notes`, `uri` (first
    /// non-empty), `totp` (the current code, computed now), or the exact name of a custom field. The prefix
    /// `field:` forces a custom field, for fields named like a built-in one. Linked fields have no value.
    ///
    /// # Errors
    /// [`Error::Locked`], [`Error::NotSynced`], [`Error::NotFound`] (no item, no such field, or an empty value),
    /// [`Error::Ambiguous`] (two custom fields with the name), [`Error::Decrypt`].
    pub fn resolve(&self, item: &ItemRef, field: &str) -> Result<Secret> {
        let s = self.session()?;
        resolve_in(&s, item, field)
    }
}

fn resolve_in(s: &Session, item: &ItemRef, field: &str) -> Result<Secret> {
    let d = s.data();
    if d.dead {
        return Err(Error::Locked);
    }
    if !d.synced {
        return Err(Error::NotSynced);
    }
    let ci = d
        .by_id
        .get(&item.id)
        .and_then(|i| d.ciphers.get(*i))
        .ok_or(Error::NotFound)?;
    let container = container_key(&d, ci)?;
    let item_key = ItemKey::open(&container, ci)?;
    let key = item_key.bytes();
    let f = field.trim();
    let fl = f.to_lowercase();
    let value: Zeroizing<Vec<u8>> = if fl.starts_with(CUSTOM_PREFIX) {
        custom_field(key, ci, &f[CUSTOM_PREFIX.len()..])?
    } else {
        match fl.as_str() {
            "password" => login_field(key, ci, |l| l.password.as_deref())?,
            "username" | "login" => login_field(key, ci, |l| l.username.as_deref())?,
            "notes" => decrypt_opt(key, ci.notes.as_deref())?.unwrap_or_default(),
            "uri" => first_uri(key, ci)?,
            "totp" => {
                let seed = login_field(key, ci, |l| l.totp.as_deref())?;
                if seed.is_empty() {
                    return Err(Error::NotFound);
                }
                Zeroizing::new(totp(&seed, SystemTime::now())?.expose().to_vec())
            }
            _ => custom_field(key, ci, f)?,
        }
    };
    if value.is_empty() {
        return Err(Error::NotFound);
    }
    Ok(Secret::from(value))
}

/// The key that protects the item: the organization key or the user key.
fn container_key(d: &VaultData, ci: &ApiCipher) -> Result<Arc<KeyCell>> {
    if let Some(org) = ci.organization_id.as_deref().filter(|o| !o.is_empty()) {
        return d.org_keys.get(org).cloned().ok_or(Error::NotFound);
    }
    d.user_key.clone().ok_or(Error::Locked)
}

/// The key for the item fields: the per-item key when the cipher has one, else the container key.
enum ItemKey<'a> {
    Container(crate::secret::KeyRef<'a>),
    Own(Zeroizing<Vec<u8>>),
}

impl<'a> ItemKey<'a> {
    fn open(container: &'a Arc<KeyCell>, ci: &ApiCipher) -> Result<Self> {
        let ck = container.bytes().ok_or(Error::Locked)?;
        match ci.key.as_deref().filter(|k| !k.is_empty()) {
            None => Ok(ItemKey::Container(ck)),
            Some(k) => Ok(ItemKey::Own(encstring::decrypt(&ck, k)?)),
        }
    }

    fn bytes(&self) -> &[u8] {
        match self {
            ItemKey::Container(k) => k,
            ItemKey::Own(v) => v,
        }
    }
}

fn decrypt_opt(key: &[u8], s: Option<&str>) -> Result<Option<Zeroizing<Vec<u8>>>> {
    match s {
        None | Some("") => Ok(None),
        Some(s) => encstring::decrypt(key, s).map(Some),
    }
}

fn login_field<'a>(
    key: &[u8],
    ci: &'a ApiCipher,
    get: impl Fn(&'a crate::session::ApiLogin) -> Option<&'a str>,
) -> Result<Zeroizing<Vec<u8>>> {
    let l = ci.login.as_ref().ok_or(Error::NotFound)?;
    Ok(decrypt_opt(key, get(l))?.unwrap_or_default())
}

fn first_uri(key: &[u8], ci: &ApiCipher) -> Result<Zeroizing<Vec<u8>>> {
    let l = ci.login.as_ref().ok_or(Error::NotFound)?;
    for u in l.uris.iter().flatten() {
        if let Some(v) = decrypt_opt(key, u.uri.as_deref())?
            && !v.is_empty()
        {
            return Ok(v);
        }
    }
    Err(Error::NotFound)
}

/// Matches by exact decrypted name; two fields with the same name are ambiguous. Linked fields (type 3) carry
/// no value.
fn custom_field(key: &[u8], ci: &ApiCipher, name: &str) -> Result<Zeroizing<Vec<u8>>> {
    if name.is_empty() {
        return Err(Error::NotFound);
    }
    let mut idx: Option<usize> = None;
    let fields = ci.fields.as_deref().unwrap_or_default();
    for (i, f) in fields.iter().enumerate() {
        let eq = matches!(decrypt_opt(key, f.name.as_deref()), Ok(Some(n)) if n.as_slice() == name.as_bytes());
        if !eq {
            continue;
        }
        if idx.is_some() {
            return Err(Error::Ambiguous);
        }
        idx = Some(i);
    }
    let f = idx
        .and_then(|i| fields.get(i))
        .filter(|f| f.kind != 3)
        .ok_or(Error::NotFound)?;
    Ok(decrypt_opt(key, f.value.as_deref())?.unwrap_or_default())
}
