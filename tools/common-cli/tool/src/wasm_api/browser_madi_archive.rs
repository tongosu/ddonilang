use super::DdnAuthoredMadiHandoff;
use crate::logical_input_tape::LogicalMadiSeal;
use js_sys::{ArrayBuffer, Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};
use web_sys::{AesGcmParams, Crypto, CryptoKey, SubtleCrypto};

const DOMAIN: &[u8] = b"ddn.browser.logical-madi-archive.v1\0";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const ARCHIVE_LIMIT: usize = 2_100_000;

fn archive_error() -> JsValue {
    JsValue::from_str("E_LOGICAL_INPUT_MADI_ARCHIVE: 브라우저 봉인본을 보호하거나 열 수 없습니다")
}

fn browser_crypto(key: &CryptoKey) -> Result<SubtleCrypto, JsValue> {
    let algorithm = key.algorithm().map_err(|_| archive_error())?;
    let is_aes_gcm = Reflect::get(&algorithm, &"name".into()).ok().and_then(|v| v.as_string()).as_deref() == Some("AES-GCM");
    let length = Reflect::get(&algorithm, &"length".into()).ok().and_then(|v| v.as_f64());
    if key.extractable() || !is_aes_gcm || length != Some(256.0) {
        return Err(archive_error());
    }
    let crypto: Crypto = Reflect::get(&js_sys::global(), &"crypto".into())
        .and_then(JsCast::dyn_into).map_err(|_| archive_error())?;
    Ok(crypto.subtle())
}

fn parameters(nonce: &[u8]) -> AesGcmParams {
    let params = AesGcmParams::new("AES-GCM", &Uint8Array::from(nonce));
    params.set_additional_data(&Uint8Array::from(DOMAIN));
    params.set_tag_length(128);
    params
}

// Use one one-shot callback for both outcomes so a rejected Promise also
// releases the Rust closure. WebCrypto returns an ArrayBuffer on success.
fn map_crypto<F>(promise: Promise, map: F) -> Result<Promise, JsValue>
where F: FnOnce(Uint8Array) -> Result<JsValue, JsValue> + 'static {
    let finish = Closure::once_into_js(move |result: JsValue| -> Result<JsValue, JsValue> {
        let buffer: ArrayBuffer = result.dyn_into().map_err(|_| archive_error())?;
        map(Uint8Array::new(&buffer))
    });
    let then: Function = Reflect::get(&promise, &"then".into())?.dyn_into()?;
    then.call2(promise.as_ref(), &finish, &finish)?.dyn_into()
}

#[wasm_bindgen]
impl DdnAuthoredMadiHandoff {
    /// Protect the issued packet with the browser host's non-exportable key.
    /// Hosts should retain the key in their origin's private storage.
    pub fn protect_browser_archive(&self, key: &CryptoKey) -> Result<Promise, JsValue> {
        let packet = self.packet.as_ref().filter(|_| self.seal.is_some()).ok_or_else(archive_error)?;
        if packet.len() > ARCHIVE_LIMIT - DOMAIN.len() - NONCE_LEN - TAG_LEN { return Err(archive_error()); }
        let crypto = browser_crypto(key)?;
        let mut nonce = [0; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| archive_error())?;
        let promise = crypto.encrypt_with_object_and_buffer_source(
            &parameters(&nonce), key, &Uint8Array::from(packet.as_slice()),
        ).map_err(|_| archive_error())?;
        map_crypto(promise, move |ciphertext| {
            let length = DOMAIN.len() + NONCE_LEN + ciphertext.length() as usize;
            if length > ARCHIVE_LIMIT {
                return Err(archive_error());
            }
            let archive = Uint8Array::new_with_length(length as u32);
            archive.set(&Uint8Array::from(DOMAIN), 0);
            archive.set(&Uint8Array::from(nonce.as_slice()), DOMAIN.len() as u32);
            archive.set(&ciphertext, (DOMAIN.len() + NONCE_LEN) as u32);
            Ok(archive.into())
        })
    }
}

/// Authenticated archive bytes recreate an opaque witness. The receiving VM
/// still checks the independent, reconstructed parent and the original input.
#[wasm_bindgen]
pub fn open_browser_madi_archive(archive: &[u8], key: &CryptoKey) -> Result<Promise, JsValue> {
    if archive.len() > ARCHIVE_LIMIT {
        return Err(archive_error());
    }
    let (nonce, ciphertext) = archive.strip_prefix(DOMAIN)
        .and_then(|body| body.split_first_chunk::<NONCE_LEN>())
        .filter(|(_, ciphertext)| ciphertext.len() > TAG_LEN).ok_or_else(archive_error)?;
    let promise = browser_crypto(key)?.decrypt_with_object_and_buffer_source(
        &parameters(nonce), key, &Uint8Array::from(ciphertext),
    ).map_err(|_| archive_error())?;
    map_crypto(promise, |plaintext| {
        let packet = plaintext.to_vec();
        plaintext.fill(0, 0, plaintext.length());
        let seal = LogicalMadiSeal::for_authenticated_packet(&packet);
        Ok(DdnAuthoredMadiHandoff { packet: Some(packet), seal: Some(seal) }.into())
    })
}

/// Ordinary live continuation uses the same authenticated envelope format, but
/// a separate admission path. The authored/model archive limit stays intact.
const ORDINARY_ARCHIVE_LIMIT: usize = crate::logical_input_tape::ORDINARY_CAPSULE_LIMIT + DOMAIN.len() + NONCE_LEN + TAG_LEN;

fn ordinary_archive_size_error() -> JsValue {
    JsValue::from_str("E_LOGICAL_INPUT_MADI_ARCHIVE: 이어가기 자료 또는 보호 포장의 크기 한도를 넘었습니다")
}
fn ordinary_archive_memory_error() -> JsValue {
    JsValue::from_str("E_LOGICAL_INPUT_MADI_ARCHIVE: 이어가기 자료를 위한 메모리가 부족합니다")
}

fn checked_ordinary_array(length: usize) -> Result<Uint8Array, JsValue> {
    let length = u32::try_from(length).map_err(|_| archive_error())?;
    let constructor = Reflect::get(&js_sys::global(), &"Uint8Array".into())?.dyn_into::<Function>()?;
    Reflect::construct(&constructor, &js_sys::Array::of1(&length.into())).map_err(|_| ordinary_archive_memory_error())?.dyn_into()
}

#[wasm_bindgen]
impl DdnAuthoredMadiHandoff {
    pub fn protect_ordinary_browser_archive(&self, key: &CryptoKey) -> Result<Promise, JsValue> {
        use crate::logical_input_tape::{ORDINARY_CAPSULE_LIMIT, ORDINARY_DOMAIN};
        let packet = self.packet.as_ref().filter(|packet| self.seal.is_some() && packet.starts_with(ORDINARY_DOMAIN))
            .ok_or_else(archive_error)?;
        if packet.len() > ORDINARY_CAPSULE_LIMIT { return Err(ordinary_archive_size_error()); }
        let expected_ciphertext = packet.len().checked_add(TAG_LEN).ok_or_else(archive_error)?;
        let length = DOMAIN.len().checked_add(NONCE_LEN).and_then(|n| n.checked_add(expected_ciphertext)).ok_or_else(archive_error)?;
        if length > ORDINARY_ARCHIVE_LIMIT { return Err(ordinary_archive_size_error()); }
        let crypto = browser_crypto(key)?;
        let mut nonce = [0; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| archive_error())?;
        let plain = checked_ordinary_array(packet.len())?;
        plain.copy_from(packet);
        let promise = crypto.encrypt_with_object_and_buffer_source(
            &parameters(&nonce), key, &plain,
        ).map_err(|_| archive_error())?;
        map_crypto(promise, move |ciphertext| {
            if ciphertext.length() as usize != expected_ciphertext { return Err(archive_error()); }
            let archive = checked_ordinary_array(length)?;
            archive.set(&Uint8Array::from(DOMAIN), 0);
            archive.set(&Uint8Array::from(nonce.as_slice()), DOMAIN.len() as u32);
            archive.set(&ciphertext, (DOMAIN.len() + NONCE_LEN) as u32);
            Ok(archive.into())
        })
    }
}

#[wasm_bindgen]
pub fn open_ordinary_browser_madi_archive(archive: Uint8Array, key: &CryptoKey) -> Result<Promise, JsValue> {
    use crate::logical_input_tape::{ORDINARY_CAPSULE_LIMIT, ORDINARY_DOMAIN};
    let length = archive.length() as usize;
    let header = DOMAIN.len() + NONCE_LEN;
    if length > ORDINARY_ARCHIVE_LIMIT { return Err(ordinary_archive_size_error()); }
    if length <= header + TAG_LEN { return Err(archive_error()); }
    if archive.subarray(0, DOMAIN.len() as u32).to_vec() != DOMAIN { return Err(archive_error()); }
    let nonce = archive.subarray(DOMAIN.len() as u32, header as u32).to_vec();
    let expected_plaintext = length - header - TAG_LEN;
    if expected_plaintext > ORDINARY_CAPSULE_LIMIT { return Err(ordinary_archive_size_error()); }
    let ciphertext = archive.subarray(header as u32, length as u32);
    let promise = browser_crypto(key)?.decrypt_with_object_and_buffer_source(&parameters(&nonce), key, &ciphertext)
        .map_err(|_| archive_error())?;
    map_crypto(promise, move |plaintext| {
        if plaintext.length() as usize != expected_plaintext || !plaintext.subarray(0, ORDINARY_DOMAIN.len() as u32).to_vec().starts_with(ORDINARY_DOMAIN) {
            plaintext.fill(0, 0, plaintext.length());
            return Err(archive_error());
        }
        let mut packet = Vec::new();
        if packet.try_reserve_exact(expected_plaintext).is_err() {
            plaintext.fill(0, 0, plaintext.length());
            return Err(ordinary_archive_memory_error());
        }
        packet.resize(expected_plaintext, 0);
        plaintext.copy_to(&mut packet);
        plaintext.fill(0, 0, plaintext.length());
        let seal = LogicalMadiSeal::for_authenticated_packet(&packet);
        Ok(DdnAuthoredMadiHandoff { packet: Some(packet), seal: Some(seal) }.into())
    })
}
