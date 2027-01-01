//! The person's Talk keys on this device, as Hearth's web keeps them
//! (Hearth's web/src/screens/talk/worker.ts; docs/plans/talk-core.md,
//! section 2).
//!
//! The unlock key opens the person's Talk identities (one per key
//! generation, sealed on Hearth); they open the room keys wrapped for
//! them; those open the messages. Kept on the device:
//! - the unlock key and the device key in the platform's secret store
//!   (Keychain, the sealed file on Android), never in the store's file;
//! - the sealed identities (sealed under the unlock key) and the room keys
//!   sealed under the device key, in the store, so a start opens
//!   everything without asking Hearth or doing X-Wing again.

use crate::{Error, Result, Talk, b64, hex, unb64};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hearth_core_api::types;
use hearth_core_session::Secrets;
use hearth_crypt::identity::Identity;
use hearth_crypt::talk::{self as ct, Keyring};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Where Talk's keys stand on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyState {
    /// Open: chats read and send.
    Ready,
    /// Hearth keeps no sealed copy for this person and this device holds
    /// no key: a passkey with PRF opens them.
    NeedsPasskey,
    /// Not open yet, and Hearth did not answer.
    #[default]
    Unavailable,
}

/// The open keys, held in memory only.
#[derive(Default)]
pub(crate) struct Keys {
    pub(crate) ring: Option<Keyring>,
    pub(crate) device: Option<Zeroizing<[u8; 32]>>,
    pub(crate) state: KeyState,
}

/// One of the person's identities as kept (sealed under the unlock key).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct KeptIdentity {
    pub(crate) pgen: u32,
    pub(crate) public: String,
    pub(crate) sealed: String,
}

/// What the device key's seals are bound to.
const LOCAL_AAD: &[u8] = b"hearth native talk device v1";
/// The setting holding the sealed identities.
const IDENTITIES: &str = "talk.identities";
/// The setting holding the last key number taken (talk-rooms' keysTo).
/// Versions before Hearth Talk 0.2.7 counted under "talk.keys_to" and could
/// keep a generation of their own that Hearth had refused in place of the
/// room's. The number starts anew under this name, so an updated device
/// takes every room's key from Hearth once more, over what it kept.
pub(crate) const KEYS_TO: &str = "talk.keys_taken_to";

/// The name of one of Talk's secrets for the person `me`.
fn secret_name(what: &str, me: i64) -> String {
    format!("talk.{what}.{me}")
}

/// Removes every key of Talk kept for the person `me` from the secret
/// store: the unlock key, the device tag and the device key. A sign-out
/// or wipe does this whether or not Talk was opened in this process
/// ([`Talk::sign_out`] when it was; the core's own sign-out when not), so
/// no key of the account outlives its session.
pub fn forget_secrets(secrets: &dyn Secrets, me: i64) {
    for what in ["unlock", "tag", "device"] {
        secrets.delete(&secret_name(what, me));
    }
}

impl Talk {
    fn secret_name(&self, what: &str) -> String {
        secret_name(what, self.me)
    }

    /// Where the keys stand.
    pub fn key_state(&self) -> KeyState {
        self.lock_keys().state
    }

    /// Runs `f` with the open keyring; [`Error::Locked`] when closed.
    pub(crate) fn with_ring<T>(&self, f: impl FnOnce(&mut Keyring) -> Result<T>) -> Result<T> {
        let mut k = self.lock_keys();
        f(k.ring.as_mut().ok_or(Error::Locked)?)
    }

    /// The device key: made once, kept in the secret store.
    fn device_key(&self) -> Zeroizing<[u8; 32]> {
        let mut k = self.lock_keys();
        if let Some(d) = &k.device {
            return d.clone();
        }
        let name = self.secret_name("device");
        let key = self
            .secrets
            .get(&name)
            .and_then(|s| unb64(&s).ok())
            .and_then(|v| <[u8; 32]>::try_from(v.as_slice()).ok())
            .map(Zeroizing::new)
            .unwrap_or_else(|| {
                let fresh = hearth_crypt::random_key().map(|k| Zeroizing::new(*k)).unwrap_or_else(|_| {
                    // The system's random source failing is not survivable
                    // for crypto; a zero key would be worse than stopping.
                    panic!("no random numbers for the device key")
                });
                self.secrets.set(&name, &b64(&*fresh));
                fresh
            });
        k.device = Some(key.clone());
        key
    }

    /// Seals bytes under the device key: a 12-byte nonce, then AES-256-GCM.
    pub(crate) fn seal_local(&self, plain: &[u8]) -> Vec<u8> {
        let key = self.device_key();
        let nonce: [u8; 12] = rand::random();
        let c = Aes256Gcm::new((&*key).into());
        let sealed = c
            .encrypt(&Nonce::from(nonce), Payload { msg: plain, aad: LOCAL_AAD })
            .expect("AES-GCM seals any length the store holds");
        [nonce.as_slice(), &sealed].concat()
    }

    /// Opens what [`Talk::seal_local`] sealed.
    pub(crate) fn open_local(&self, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        if sealed.len() < 12 + 16 {
            return Err(Error::Crypto);
        }
        let key = self.device_key();
        let c = Aes256Gcm::new((&*key).into());
        let nonce: [u8; 12] = sealed[..12].try_into().map_err(|_| Error::Crypto)?;
        c.decrypt(&Nonce::from(nonce), Payload { msg: &sealed[12..], aad: LOCAL_AAD })
            .map(Zeroizing::new)
            .map_err(|_| Error::Crypto)
    }

    /// Opens what this device kept for the person, without Hearth.
    pub(crate) fn open_kept(&self) -> Result<KeyState> {
        let Some(unlock) = self.kept_unlock() else { return Ok(self.key_state()) };
        let Some(ids) = self.store.setting(IDENTITIES)? else { return Ok(self.key_state()) };
        let ids: Vec<KeptIdentity> = serde_json::from_str(&ids).map_err(|_| Error::Crypto)?;
        match self.build_ring(&unlock, &ids) {
            Ok(ring) => {
                self.set_ring(ring)?;
                Ok(KeyState::Ready)
            }
            // Kept keys that no longer open (another sign-in's, a changed
            // identity): forgotten, and opened again from Hearth.
            Err(_) => {
                self.forget()?;
                Ok(self.key_state())
            }
        }
    }

    fn kept_unlock(&self) -> Option<Zeroizing<[u8; 32]>> {
        let v = unb64(&self.secrets.get(&self.secret_name("unlock"))?).ok()?;
        <[u8; 32]>::try_from(v.as_slice()).ok().map(Zeroizing::new)
    }

    /// A keyring with the person's identities opened.
    fn build_ring(&self, unlock: &[u8; 32], ids: &[KeptIdentity]) -> Result<Keyring> {
        let mut ring = Keyring::new(self.me as u64);
        for id in ids {
            let opened = ct::open_identity(unlock, &unb64(&id.sealed)?, &unb64(&id.public)?, self.me as u64, id.pgen)?;
            ring.add_identity(id.pgen, opened);
        }
        Ok(ring)
    }

    /// A ring of its own with the person's identities and no room's key.
    pub(crate) fn identity_ring(&self) -> Result<Keyring> {
        let unlock = self.kept_unlock().ok_or(Error::Locked)?;
        let ids = self.store.setting(IDENTITIES)?.ok_or(Error::Locked)?;
        self.build_ring(&unlock, &serde_json::from_str::<Vec<KeptIdentity>>(&ids).map_err(|_| Error::Crypto)?)
    }

    /// Makes `ring` the open one, with everyone's signing keys and every
    /// room key kept on the device.
    fn set_ring(&self, mut ring: Keyring) -> Result<()> {
        for (user, pgen, key) in self.store.talk_signers()? {
            // The person's own keys come from their identities.
            if user != self.me {
                let _ = ring.add_signer(user as u64, pgen as u32, &key);
            }
        }
        for (room, g, sealed) in self.store.talk_room_keys()? {
            if let Ok(raw) = self.open_local(&sealed)
                && let Ok(k) = <[u8; 32]>::try_from(raw.as_slice())
            {
                ring.add_room_key(room as u64, g as u32, Zeroizing::new(k));
            }
        }
        let mut k = self.lock_keys();
        k.ring = Some(ring);
        k.state = KeyState::Ready;
        Ok(())
    }

    /// Keeps a newly opened unlock key and the identities it opens.
    pub(crate) fn keep(&self, unlock: &[u8; 32], ids: Vec<KeptIdentity>, tag: &str) -> Result<KeyState> {
        let ring = self.build_ring(unlock, &ids)?;
        self.secrets.set(&self.secret_name("unlock"), &b64(unlock));
        self.secrets.set(&self.secret_name("tag"), tag);
        self.store.set_setting(IDENTITIES, &serde_json::to_string(&ids).unwrap_or_default())?;
        self.set_ring(ring)?;
        self.observer.key_state(KeyState::Ready);
        Ok(KeyState::Ready)
    }

    /// Forgets the keys and everything of Talk on the device (kept keys of
    /// another sign-in), as the web wipes its keystore.
    fn forget(&self) -> Result<()> {
        for what in ["unlock", "tag"] {
            self.secrets.delete(&self.secret_name(what));
        }
        self.store.wipe_talk()?;
        self.lock_opened().clear();
        let mut k = self.lock_keys();
        k.ring = None;
        k.state = KeyState::Unavailable;
        Ok(())
    }

    /// Signing out or a remote wipe: the live stream stops and every key
    /// of Talk leaves the secret store (the unlock key, the device tag and
    /// the device key, so room keys sealed under it never open again). The
    /// store's rows go with the account's store file.
    pub fn sign_out(&self) {
        self.stop();
        forget_secrets(self.secrets.as_ref(), self.me);
        self.lock_opened().clear();
        let mut k = self.lock_keys();
        k.ring = None;
        k.device = None;
        k.state = KeyState::Unavailable;
    }

    /// Opens Talk: what is kept, else Hearth's sealed copy, else new keys
    /// for a person who has none; then the chat list. NeedsPasskey when
    /// Hearth keeps no sealed copy and nothing is kept here.
    pub async fn open(&self) -> Result<KeyState> {
        let since = self.list_stamp();
        // No X-Hearth-Talk: it asks for Encrypted chats between servers,
        // which this core does not read yet.
        let list = match self.api.talk_rooms(None, Some(self.keys_to()?)).await {
            Ok(l) => l,
            Err(hearth_core_api::Error::Offline) => return Ok(self.key_state()),
            Err(e) => return Err(e.into()),
        };
        // Kept for another sign-in (Hearth's device tag differs): start again.
        if self.key_state() == KeyState::Ready
            && self.secrets.get(&self.secret_name("tag")).is_some_and(|t| t != list.me.tag)
        {
            self.forget()?;
        }
        if self.key_state() != KeyState::Ready {
            let state = if !list.me.ready {
                self.set_up(list.me.new_keys_sealed_copy, &list.me.tag).await?
            } else if list.me.sealed_copy {
                self.unlock_sealed_copy().await?
            } else {
                KeyState::NeedsPasskey
            };
            self.lock_keys().state = state;
            if state != KeyState::Ready {
                self.observer.key_state(state);
                return Ok(state);
            }
            // The list asked for before the keys were open named keys
            // after a number this device does not hold: ask from the start.
            let since = self.list_stamp();
            self.take_list(self.api.talk_rooms(None, Some(0)).await?, since).await?;
        } else {
            self.take_list(list, since).await?;
        }
        self.flush().await;
        Ok(KeyState::Ready)
    }

    /// The unlock key from Hearth's sealed copy (recorded in Hearth's
    /// audit log).
    async fn unlock_sealed_copy(&self) -> Result<KeyState> {
        let u = self.api.talk_unlock().await?;
        let unlock = Zeroizing::new(<[u8; 32]>::try_from(unb64(&u.unlock)?.as_slice()).map_err(|_| Error::Crypto)?);
        self.keep(&unlock, u.identities.iter().map(kept).collect(), &u.tag)
    }

    /// The person's first Talk keys: made here, the sealed identity posted,
    /// the unlock key with it only when Hearth keeps sealed copies of new
    /// keys.
    async fn set_up(&self, sealed_copy: bool, tag: &str) -> Result<KeyState> {
        let unlock = hearth_crypt::random_key()?;
        let id = Identity::generate()?;
        let sealed = ct::seal_identity(&unlock, &id, self.me as u64, 1)?;
        let public = id.public_bundle();
        let me = self
            .api
            .talk_keys(&types::TalkKeysInputBody {
                public: b64(&public),
                sealed: b64(&sealed),
                unlock: sealed_copy.then(|| b64(&*unlock)),
            })
            .await?;
        let tag = if me.tag.is_empty() { tag.to_string() } else { me.tag };
        self.keep(&unlock, vec![KeptIdentity { pgen: 1, public: b64(&public), sealed: b64(&sealed) }], &tag)
    }

    /// Opens the keys with a passkey's PRF output (WebAuthn's prf
    /// extension, evaluated at [`hearth_crypt::talk::prf_input`]): its
    /// wrap of the unlock key, found by the credential id's hash.
    pub async fn unlock_with_passkey(&self, credential_id: &str, prf_output: &[u8]) -> Result<KeyState> {
        let k = self.api.talk_identities().await?;
        let hash = cred_hash(credential_id)?;
        let Some(w) = k.wraps.iter().find(|w| w.cred_hash == hex(&hash)) else {
            return Ok(KeyState::NeedsPasskey);
        };
        let unlock = ct::prf_unwrap(prf_output, &unb64(&w.wrap)?, self.me as u64)?;
        self.keep(&unlock, k.identities.iter().map(kept).collect(), &k.tag)?;
        let since = self.list_stamp();
        self.take_list(self.api.talk_rooms(None, Some(0)).await?, since).await?;
        Ok(KeyState::Ready)
    }

    /// Adds this passkey's wrap of the unlock key on Hearth, so the next
    /// device opens Talk with the passkey alone.
    pub async fn add_passkey_unlock(&self, credential_id: &str, prf_output: &[u8]) -> Result<()> {
        let unlock = self.kept_unlock().ok_or(Error::Locked)?;
        let hash = cred_hash(credential_id)?;
        let wrap = ct::prf_wrap(prf_output, &unlock, self.me as u64, &hash)?;
        self.api.talk_prf_wrap(&types::TalkPrfWrapInputBody { cred_hash: hex(&hash), wrap: b64(&wrap) }).await?;
        Ok(())
    }

    /// A WebAuthn request (JSON, `publicKey` options) asking any of the
    /// person's passkeys for the PRF output at Talk's one input, for the
    /// platform's passkey API. The challenge is random and never sent to
    /// Hearth: the assertion only opens a key on this device.
    pub fn passkey_request(&self) -> String {
        use base64::Engine;
        let url = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let challenge: [u8; 32] = rand::random();
        let host = url::Url::parse(&self.api.site_url("/")).ok().and_then(|u| u.host_str().map(str::to_string));
        serde_json::json!({
            "challenge": url.encode(challenge),
            "rpId": host.unwrap_or_default(),
            "userVerification": "required",
            "allowCredentials": [],
            "extensions": {"prf": {"eval": {"first": url.encode(ct::prf_input())}}},
        })
        .to_string()
    }

    /// Takes people's signing keys; a fingerprint that differs from the
    /// one first seen is taken (Talk never blocks) and reported.
    pub(crate) fn take_signers(&self, signers: &[types::TalkSigner]) -> Result<Vec<i64>> {
        let mut changed = Vec::new();
        for s in signers {
            let key = unb64(&s.key)?;
            if self.store.put_talk_signer(s.user, s.pgen, &key, &s.fingerprint)? {
                changed.push(s.user);
            }
            if s.user != self.me {
                self.with_ring(|r| Ok(r.add_signer(s.user as u64, s.pgen as u32, &key)?))?;
            }
        }
        Ok(changed)
    }

    /// Opens new room key generations wrapped for the person: each one's
    /// signature and commitment checked, then kept sealed. Answers the
    /// generations that did not open.
    pub(crate) fn take_room_keys(&self, keys: &[types::TalkRoomKey]) -> Result<usize> {
        let mut failed = 0;
        for k in keys {
            let opened = (|| -> Result<Zeroizing<[u8; 32]>> {
                let commit: [u8; 32] = unb64(&k.commitment)?.try_into().map_err(|_| Error::Crypto)?;
                let key = self.with_ring(|r| {
                    Ok(r.open_generation(
                        &unb64(&k.wrap)?,
                        k.room as u64,
                        k.r#gen as u32,
                        k.creator as u64,
                        k.creator_pgen as u32,
                        &commit,
                        &unb64(&k.signature)?,
                    )?)
                })?;
                Ok(Zeroizing::new(*key))
            })();
            match opened {
                Ok(key) => self.store.put_talk_room_key(k.room, k.r#gen, &self.seal_local(&*key))?,
                Err(Error::Locked) => return Err(Error::Locked),
                Err(_) => failed += 1,
            }
        }
        Ok(failed)
    }

    /// Keeps a room key this device made (a new generation Hearth took).
    pub(crate) fn keep_room_key(&self, room: i64, g: i64, key: &[u8; 32]) -> Result<()> {
        self.store.put_talk_room_key(room, g, &self.seal_local(key))?;
        Ok(())
    }

    /// The last key number taken from Hearth.
    pub(crate) fn keys_to(&self) -> Result<i64> {
        Ok(self.store.setting(KEYS_TO)?.and_then(|v| v.parse().ok()).unwrap_or(0))
    }
}

fn kept(i: &types::TalkIdentity) -> KeptIdentity {
    KeptIdentity { pgen: i.pgen as u32, public: i.public.clone(), sealed: i.sealed.clone() }
}

/// The SHA-256 of a credential id given in base64url (what Hearth files
/// a passkey's wrap under).
fn cred_hash(credential_id: &str) -> Result<[u8; 32]> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(credential_id.trim_end_matches('='))
        .map_err(|_| Error::Crypto)?;
    Ok(Sha256::digest(raw).into())
}
