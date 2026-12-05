//! Secret store: an Android Keystore key and a private file.
//!
//! Each value is encrypted with AES-256-GCM under a key that the Android
//! Keystore generates and never exports (`rustnote_secrets`). The file in the
//! app's private files directory holds, for each entry, the random IV and the
//! ciphertext with its tag. Other apps cannot read the file, and a copy of it
//! cannot be decrypted away from the device's keystore.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use jni::objects::{JByteArray, JObject};
use jni::strings::JNIStr;
use jni::sys::jint;
use jni::{jni_sig, jni_str, Env, JValue};
use pronote_store::{SecretStore, StoreError};

use super::java::{self, call, object, static_call, JavaError, JavaResult};

/// Alias of the AES-256-GCM key in the Android Keystore.
const KEY_ALIAS: &str = "rustnote_secrets";
/// Entry file, under the app's private files directory.
const FILE_NAME: &str = "rustnote/secrets.bin";
/// First bytes of the file.
const MAGIC: &[u8; 4] = b"RNS1";
/// Length of the IV the keystore cipher draws for each encryption.
const IV_LEN: usize = 12;
const TAG_BITS: jint = 128;
const ENCRYPT_MODE: jint = 1;
const DECRYPT_MODE: jint = 2;
/// `KeyProperties.PURPOSE_ENCRYPT | PURPOSE_DECRYPT`.
const KEY_PURPOSES: jint = 3;
/// Upper bound for one length in the file, so a damaged one cannot ask for
/// all of memory.
const MAX_LEN: usize = 1 << 20;

/// Key (UTF-8) to IV followed by ciphertext and tag.
type Entries = BTreeMap<Vec<u8>, Vec<u8>>;

/// Serialises the read-modify-write of the file across threads.
static FILE_LOCK: Mutex<()> = Mutex::new(());
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// [`SecretStore`] for Android. The file is read at each call and rewritten
/// after a change, so the entries never sit in memory longer than a call.
pub(crate) struct KeystoreSecretStore;

impl SecretStore for KeystoreSecretStore {
    fn get(&self, key: &str) -> Option<String> {
        let mut entries = locked()?;
        let plain = decrypt(&entries.remove(key.as_bytes())?).ok()?;
        String::from_utf8(plain).ok()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        let _lock = FILE_LOCK.lock().map_err(|_| unavailable())?;
        let blob = encrypt(value.as_bytes()).map_err(|e| StoreError::Unavailable(e.to_string()))?;
        let file = FILE.get().ok_or_else(unavailable)?;
        let mut entries = load(file);
        entries.insert(key.as_bytes().to_vec(), blob);
        save(file, &entries)
    }

    fn delete(&self, key: &str) {
        let Ok(_lock) = FILE_LOCK.lock() else {
            return;
        };
        let Some(file) = FILE.get() else {
            return;
        };
        let mut entries = load(file);
        if entries.remove(key.as_bytes()).is_none() {
            return;
        }
        if let Err(error) = save(file, &entries) {
            log::error!("delete an entry of {}: {error}", file.display());
        }
    }

    fn clear(&self) {
        let Ok(_lock) = FILE_LOCK.lock() else {
            return;
        };
        if let Some(file) = FILE.get() {
            match fs::remove_file(file) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(error) => log::error!("remove {}: {error}", file.display()),
            }
        }
        if let Err(error) = java::with_context(delete_key) {
            log::error!("delete the keystore key: {error}");
        }
    }
}

/// Reads the entries under the file lock.
fn locked() -> Option<Entries> {
    let _lock = FILE_LOCK.lock().ok()?;
    Some(load(FILE.get()?))
}

/// Locates the entry file, once Kotlin has given the application context.
pub(crate) fn init(env: &mut Env<'_>) -> JavaResult<()> {
    let dir = java::files_dir(env)?;
    let _ = FILE.set(PathBuf::from(dir).join(FILE_NAME));
    Ok(())
}

fn unavailable() -> StoreError {
    StoreError::Unavailable("secret store is starting".to_owned())
}

/// Reads the entries, or none when the file is missing or damaged.
fn load(file: &Path) -> Entries {
    let bytes = match fs::read(file) {
        Ok(bytes) if bytes.len() <= MAX_LEN => bytes,
        _ => return Entries::new(),
    };
    match parse(&bytes) {
        Ok(entries) => entries,
        Err(error) => {
            log::warn!(
                "{}: {error}, starting an empty secret store",
                file.display()
            );
            Entries::new()
        }
    }
}

fn parse(bytes: &[u8]) -> Result<Entries, &'static str> {
    let mut rest = bytes;
    if take(&mut rest, 4)? != MAGIC {
        return Err("unknown format");
    }
    let mut entries = Entries::new();
    while !rest.is_empty() {
        let key_len = length(&mut rest)?;
        let key = take(&mut rest, key_len)?;
        let blob_len = length(&mut rest)?;
        let blob = take(&mut rest, blob_len)?;
        if blob.len() <= IV_LEN {
            return Err("entry without ciphertext");
        }
        entries.insert(key.to_vec(), blob.to_vec());
    }
    Ok(entries)
}

fn length(rest: &mut &[u8]) -> Result<usize, &'static str> {
    let bytes = take(rest, 4)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
}

/// Cuts `len` bytes off the front of `rest`.
fn take<'a>(rest: &mut &'a [u8], len: usize) -> Result<&'a [u8], &'static str> {
    if len > MAX_LEN {
        return Err("length out of range");
    }
    let (head, tail) = rest.split_at_checked(len).ok_or("truncated file")?;
    *rest = tail;
    Ok(head)
}

/// Writes the entries through a temporary file, so that a crash leaves the
/// previous file whole.
fn save(file: &Path, entries: &Entries) -> Result<(), StoreError> {
    let mut bytes = MAGIC.to_vec();
    for (key, blob) in entries {
        bytes.extend_from_slice(&(key.len() as u32).to_le_bytes());
        bytes.extend_from_slice(key);
        bytes.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        bytes.extend_from_slice(blob);
    }
    let temporary = file.with_extension("tmp");
    let write = fs::create_dir_all(file.parent().unwrap_or(file))
        .and_then(|()| fs::File::create(&temporary))
        .and_then(|mut file| {
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, file));
    write.map_err(|error| StoreError::Unavailable(format!("{}: {error}", file.display())))
}

/// Encrypts `plain`, giving the IV followed by the ciphertext and its tag.
fn encrypt(plain: &[u8]) -> JavaResult<Vec<u8>> {
    java::with_context(|env, _| {
        let cipher = cipher(env)?;
        let key = key(env)?;
        call(
            env,
            &cipher,
            jni_str!("init"),
            jni_sig!("(ILjava/security/Key;)V"),
            &[ENCRYPT_MODE.into(), JValue::Object(&key)],
        )?;
        let input = env.byte_array_from_slice(plain)?;
        let sealed = object(
            env,
            &cipher,
            jni_str!("doFinal"),
            jni_sig!("([B)[B"),
            &[JValue::Object(&input)],
        )?;
        let iv = object(env, &cipher, jni_str!("getIV"), jni_sig!("()[B"), &[])?;
        let mut blob = bytes(env, iv)?;
        blob.extend_from_slice(&bytes(env, sealed)?);
        Ok(blob)
    })
}

/// Undoes [`encrypt`]. A wrong tag is one of its errors.
fn decrypt(blob: &[u8]) -> JavaResult<Vec<u8>> {
    let (iv, sealed) = blob
        .split_at_checked(IV_LEN)
        .ok_or(JavaError::Refused("entry shorter than an IV".to_owned()))?;
    java::with_context(|env, _| {
        let cipher = cipher(env)?;
        let key = key(env)?;
        let iv = env.byte_array_from_slice(iv)?;
        let params = env.new_object(
            jni_str!("javax/crypto/spec/GCMParameterSpec"),
            jni_sig!("(I[B)V"),
            &[TAG_BITS.into(), JValue::Object(&iv)],
        )?;
        call(
            env,
            &cipher,
            jni_str!("init"),
            jni_sig!("(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V"),
            &[
                DECRYPT_MODE.into(),
                JValue::Object(&key),
                JValue::Object(&params),
            ],
        )?;
        let input = env.byte_array_from_slice(sealed)?;
        let plain = object(
            env,
            &cipher,
            jni_str!("doFinal"),
            jni_sig!("([B)[B"),
            &[JValue::Object(&input)],
        )?;
        bytes(env, plain)
    })
}

fn cipher<'e>(env: &mut Env<'e>) -> JavaResult<JObject<'e>> {
    let transformation = env.new_string("AES/GCM/NoPadding")?;
    Ok(static_call(
        env,
        jni_str!("javax/crypto/Cipher"),
        jni_str!("getInstance"),
        jni_sig!("(Ljava/lang/String;)Ljavax/crypto/Cipher;"),
        &[JValue::Object(&transformation)],
    )?
    .l()?)
}

/// Opens the Android Keystore.
fn keystore<'e>(env: &mut Env<'e>) -> JavaResult<JObject<'e>> {
    let kind = env.new_string("AndroidKeyStore")?;
    let store = static_call(
        env,
        jni_str!("java/security/KeyStore"),
        jni_str!("getInstance"),
        jni_sig!("(Ljava/lang/String;)Ljava/security/KeyStore;"),
        &[JValue::Object(&kind)],
    )?
    .l()?;
    call(
        env,
        &store,
        jni_str!("load"),
        jni_sig!("(Ljava/security/KeyStore$LoadStoreParameter;)V"),
        &[JValue::Object(&JObject::null())],
    )?;
    Ok(store)
}

/// The encryption key, generated with 256 bits on first use.
fn key<'e>(env: &mut Env<'e>) -> JavaResult<JObject<'e>> {
    let store = keystore(env)?;
    let alias = env.new_string(KEY_ALIAS)?;
    let key = call(
        env,
        &store,
        jni_str!("getKey"),
        jni_sig!("(Ljava/lang/String;[C)Ljava/security/Key;"),
        &[JValue::Object(&alias), JValue::Object(&JObject::null())],
    )?
    .l()?;
    if !java::is_null(&key) {
        return Ok(key);
    }
    let algorithm = env.new_string("AES")?;
    let provider = env.new_string("AndroidKeyStore")?;
    let generator = static_call(
        env,
        jni_str!("javax/crypto/KeyGenerator"),
        jni_str!("getInstance"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;"),
        &[JValue::Object(&algorithm), JValue::Object(&provider)],
    )?
    .l()?;
    let mut builder = env.new_object(
        jni_str!("android/security/keystore/KeyGenParameterSpec$Builder"),
        jni_sig!("(Ljava/lang/String;I)V"),
        &[JValue::Object(&alias), KEY_PURPOSES.into()],
    )?;
    for (method, value) in [
        (jni_str!("setBlockModes"), "GCM"),
        (jni_str!("setEncryptionPaddings"), "NoPadding"),
    ] {
        builder = string_varargs(env, &builder, method, value)?;
    }
    builder = object(
        env,
        &builder,
        jni_str!("setKeySize"),
        jni_sig!("(I)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[256.into()],
    )?;
    let spec = object(
        env,
        &builder,
        jni_str!("build"),
        jni_sig!("()Landroid/security/keystore/KeyGenParameterSpec;"),
        &[],
    )?;
    call(
        env,
        &generator,
        jni_str!("init"),
        jni_sig!("(Ljava/security/spec/AlgorithmParameterSpec;)V"),
        &[JValue::Object(&spec)],
    )?;
    object(
        env,
        &generator,
        jni_str!("generateKey"),
        jni_sig!("()Ljavax/crypto/SecretKey;"),
        &[],
    )
}

/// Calls a setter of the builder that takes `String...`, with one value:
/// JNI sees the variable arguments as one array of strings.
fn string_varargs<'e, N>(
    env: &mut Env<'e>,
    builder: &JObject<'_>,
    name: N,
    value: &str,
) -> JavaResult<JObject<'e>>
where
    N: AsRef<JNIStr>,
{
    let value = env.new_string(value)?;
    let values = env.new_object_array(1, jni_str!("java/lang/String"), &value)?;
    Ok(call(
        env,
        builder,
        name,
        jni_sig!("([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[JValue::Object(values.as_ref())],
    )?
    .l()?)
}

/// Removes the key, once no entry uses it.
fn delete_key(env: &mut Env<'_>, _: &JObject<'_>) -> JavaResult<()> {
    let store = keystore(env)?;
    let alias = env.new_string(KEY_ALIAS)?;
    call(
        env,
        &store,
        jni_str!("deleteEntry"),
        jni_sig!("(Ljava/lang/String;)V"),
        &[JValue::Object(&alias)],
    )?;
    Ok(())
}

fn bytes(env: &mut Env<'_>, array: JObject<'_>) -> JavaResult<Vec<u8>> {
    let array = JByteArray::cast_local(env, array)?;
    Ok(env.convert_byte_array(&array)?)
}
