use std::fs;
use std::process::Command;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use taverne::store::settings::file::SettingsError;
use taverne::store::settings::secrets::{
    KEY_ENV, KEY_FILE_ENV, OPENROUTER, Secrets, SecretsCipher, SecretsCipherError, SecretsKeyError,
};

use super::Scratch;

const SAMPLE_KEY: [u8; 32] = [
    0x0a, 0x20, 0xfb, 0xff, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x20, 0x0a,
];

const OTHER_KEY: [u8; 32] = [0x42; 32];

const SECRET_VALUE: &str = "sk-or-v1-super-secret-value-for-encryption-tests";

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn cipher_debug_and_display_redact_key_material() {
    let cipher = SecretsCipher::from_bytes(SAMPLE_KEY);
    let debug = format!("{cipher:?}");
    let display = format!("{cipher}");
    let hex = hex_of(&SAMPLE_KEY);
    let b64 = STANDARD.encode(SAMPLE_KEY);

    assert_eq!(debug, "SecretsCipher(<redacted>)");
    assert_eq!(display, "<redacted>");
    assert!(!debug.contains(&hex));
    assert!(!debug.contains(&b64));
    assert!(!display.contains(&hex));
    assert!(!display.contains(&b64));
}

#[test]
fn encrypted_round_trip_hides_plaintext_and_rotates_nonce_every_save() {
    let scratch = Scratch::new("secrets-encrypted-roundtrip");
    let cipher = SecretsCipher::from_bytes(SAMPLE_KEY);
    let data = scratch.open().with_secrets_cipher(cipher);

    let mut secrets = Secrets::read(&data).expect("missing file reads as empty");
    secrets.add(OPENROUTER, SECRET_VALUE, "cloud");
    secrets.save(&data).expect("first encrypted save");

    let first_raw = fs::read_to_string(data.secrets()).expect("envelope exists");
    assert!(!first_raw.contains(SECRET_VALUE));
    let first_json: Value = serde_json::from_str(&first_raw).expect("envelope is JSON");
    assert_eq!(first_json["$taverne_encrypted"], json!(1));
    assert_eq!(first_json["alg"], json!("xchacha20poly1305"));
    assert_eq!(
        STANDARD
            .decode(first_json["nonce"].as_str().expect("nonce string"))
            .expect("base64 nonce")
            .len(),
        24
    );

    secrets.save(&data).expect("second encrypted save");
    let second_raw = fs::read_to_string(data.secrets()).expect("second envelope exists");
    let second_json: Value = serde_json::from_str(&second_raw).expect("second envelope is JSON");
    assert_ne!(first_json["nonce"], second_json["nonce"]);
    assert_ne!(first_json["ciphertext"], second_json["ciphertext"]);

    let reloaded = Secrets::read(&data).expect("decrypts cleanly");
    assert_eq!(reloaded.active(OPENROUTER), Some(SECRET_VALUE));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let mode = fs::metadata(data.secrets())
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn plaintext_workspace_migrates_to_encrypted_on_save() {
    let scratch = Scratch::new("secrets-migrate");
    let plain_data = scratch.open();
    let initial = Secrets::parse(r#"{"api_key_claude": "sk-ant-legacy"}"#).expect("parses");
    initial.save(&plain_data).expect("saves plaintext");
    assert!(
        fs::read_to_string(plain_data.secrets())
            .expect("reads raw")
            .contains("sk-ant-legacy")
    );

    let encrypted_data = scratch
        .open()
        .with_secrets_cipher(SecretsCipher::from_bytes(SAMPLE_KEY));
    let mut loaded = Secrets::read(&encrypted_data).expect("reads plaintext seamlessly");
    assert_eq!(loaded.active("api_key_claude"), Some("sk-ant-legacy"));

    loaded.add(OPENROUTER, SECRET_VALUE, "migrated");
    loaded.save(&encrypted_data).expect("saves encrypted");

    let on_disk = fs::read_to_string(encrypted_data.secrets()).expect("reads encrypted");
    assert!(!on_disk.contains("sk-ant-legacy"));
    assert!(!on_disk.contains(SECRET_VALUE));
    let envelope: Value = serde_json::from_str(&on_disk).expect("valid JSON");
    assert_eq!(envelope["$taverne_encrypted"], json!(1));

    let reloaded = Secrets::read(&encrypted_data).expect("decrypts migrated file");
    assert_eq!(reloaded.active("api_key_claude"), Some("sk-ant-legacy"));
    assert_eq!(reloaded.active(OPENROUTER), Some(SECRET_VALUE));
}

fn write_encrypted_fixture(scratch: &Scratch) -> (taverne::store::data_dir::DataDir, String) {
    let data = scratch
        .open()
        .with_secrets_cipher(SecretsCipher::from_bytes(SAMPLE_KEY));
    let mut secrets = Secrets::read(&data).expect("reads");
    secrets.add(OPENROUTER, SECRET_VALUE, "taverne");
    secrets.save(&data).expect("saves");
    let envelope_text = fs::read_to_string(data.secrets()).expect("raw envelope");
    (data, envelope_text)
}

#[test]
fn missing_key_and_wrong_key_fail_without_leaking_secrets() {
    let scratch = Scratch::new("secrets-key-errors");
    let (_, envelope_text) = write_encrypted_fixture(&scratch);

    let no_key_err = Secrets::read(&scratch.open()).err().expect("must fail");
    assert!(matches!(
        no_key_err,
        SettingsError::Cipher(SecretsCipherError::KeyRequired)
    ));
    let no_key_msg = no_key_err.to_string();
    assert!(no_key_msg.contains(KEY_ENV));
    assert!(no_key_msg.contains(KEY_FILE_ENV));
    assert!(!no_key_msg.contains(SECRET_VALUE));

    let parse_err = Secrets::parse(&envelope_text).err().expect("must fail");
    assert!(matches!(
        parse_err,
        SettingsError::Cipher(SecretsCipherError::KeyRequired)
    ));

    let wrong_data = scratch
        .open()
        .with_secrets_cipher(SecretsCipher::from_bytes(OTHER_KEY));
    let wrong_err = Secrets::read(&wrong_data).err().expect("wrong key fails");
    assert!(matches!(
        wrong_err,
        SettingsError::Cipher(SecretsCipherError::DecryptionFailed)
    ));
    let wrong_msg = wrong_err.to_string();
    assert!(!wrong_msg.contains(SECRET_VALUE));
    assert!(!wrong_msg.contains(&hex_of(&OTHER_KEY)));
}

#[test]
fn tampered_or_malformed_envelope_fails_without_leaking_secrets() {
    let scratch = Scratch::new("secrets-tamper-errors");
    let (encrypted_data, envelope_text) = write_encrypted_fixture(&scratch);

    let mut tampered: Value = serde_json::from_str(&envelope_text).expect("JSON");
    let mut ct = STANDARD
        .decode(tampered["ciphertext"].as_str().expect("ct"))
        .expect("b64");
    ct[0] ^= 0xff;
    tampered["ciphertext"] = Value::String(STANDARD.encode(&ct));
    fs::write(encrypted_data.secrets(), tampered.to_string()).expect("writes tampered");
    let tamper_err = Secrets::read(&encrypted_data)
        .err()
        .expect("tampered ciphertext fails");
    assert!(matches!(
        tamper_err,
        SettingsError::Cipher(SecretsCipherError::DecryptionFailed)
    ));
    assert!(!tamper_err.to_string().contains(SECRET_VALUE));

    let mut bad_version: Value = serde_json::from_str(&envelope_text).expect("JSON");
    bad_version["$taverne_encrypted"] = json!(99);
    fs::write(encrypted_data.secrets(), bad_version.to_string()).expect("writes bad version");
    assert!(matches!(
        Secrets::read(&encrypted_data),
        Err(SettingsError::Cipher(
            SecretsCipherError::UnsupportedEnvelope
        ))
    ));

    let mut bad_nonce: Value = serde_json::from_str(&envelope_text).expect("JSON");
    bad_nonce["nonce"] = Value::String(STANDARD.encode([0u8; 12]));
    fs::write(encrypted_data.secrets(), bad_nonce.to_string()).expect("writes bad nonce");
    assert!(matches!(
        Secrets::read(&encrypted_data),
        Err(SettingsError::Cipher(SecretsCipherError::MalformedEnvelope))
    ));
}

#[test]
fn loads_keys_from_base64_hex_and_key_files() {
    let scratch = Scratch::new("secrets-key-formats");
    let encoded_forms = [
        STANDARD.encode(SAMPLE_KEY),
        STANDARD_NO_PAD.encode(SAMPLE_KEY),
        URL_SAFE.encode(SAMPLE_KEY),
        URL_SAFE_NO_PAD.encode(SAMPLE_KEY),
        hex_of(&SAMPLE_KEY),
        hex_of(&SAMPLE_KEY).to_uppercase(),
        format!("  {}\n", STANDARD.encode(SAMPLE_KEY)),
    ];

    let data = scratch
        .open()
        .with_secrets_cipher(SecretsCipher::from_bytes(SAMPLE_KEY));
    let mut secrets = Secrets::read(&data).expect("reads");
    secrets.add(OPENROUTER, SECRET_VALUE, "taverne");
    secrets.save(&data).expect("saves");

    for encoded in encoded_forms {
        let cipher = SecretsCipher::from_key_str(&encoded).expect("parses key");
        let reopened = scratch.open().with_secrets_cipher(cipher);
        assert_eq!(
            Secrets::read(&reopened)
                .expect("decrypts")
                .active(OPENROUTER),
            Some(SECRET_VALUE)
        );
    }

    let raw_file = scratch.open().user().with_file_name("raw.key");
    fs::write(&raw_file, SAMPLE_KEY).expect("writes raw key");
    let raw_cipher = SecretsCipher::from_key_file(&raw_file).expect("reads raw 32 bytes");
    assert_eq!(
        Secrets::read(&scratch.open().with_secrets_cipher(raw_cipher))
            .expect("decrypts")
            .active(OPENROUTER),
        Some(SECRET_VALUE)
    );

    let b64_file = scratch.open().user().with_file_name("b64.key");
    fs::write(&b64_file, format!("{}\n", STANDARD.encode(SAMPLE_KEY))).expect("writes b64 key");
    let b64_cipher = SecretsCipher::from_key_file(&b64_file).expect("reads b64 file");
    assert_eq!(
        Secrets::read(&scratch.open().with_secrets_cipher(b64_cipher))
            .expect("decrypts")
            .active(OPENROUTER),
        Some(SECRET_VALUE)
    );

    let hex_file = scratch.open().user().with_file_name("hex.key");
    fs::write(&hex_file, format!("{}\n", hex_of(&SAMPLE_KEY))).expect("writes hex key");
    let hex_cipher = SecretsCipher::from_key_file(&hex_file).expect("reads hex file");
    assert_eq!(
        Secrets::read(&scratch.open().with_secrets_cipher(hex_cipher))
            .expect("decrypts")
            .active(OPENROUTER),
        Some(SECRET_VALUE)
    );

    assert!(matches!(
        SecretsCipher::from_key_str("not-a-valid-key"),
        Err(SecretsKeyError::InvalidEnv)
    ));
    assert!(matches!(
        SecretsCipher::from_key_str(&STANDARD.encode([1u8; 16])),
        Err(SecretsKeyError::InvalidEnv)
    ));

    let bad_file = scratch.open().user().with_file_name("bad.key");
    fs::write(&bad_file, "too-short").expect("writes bad key");
    assert!(matches!(
        SecretsCipher::from_key_file(&bad_file),
        Err(SecretsKeyError::InvalidFile { .. })
    ));

    let missing_file = scratch.open().user().with_file_name("missing.key");
    assert!(matches!(
        SecretsCipher::from_key_file(&missing_file),
        Err(SecretsKeyError::ReadFile { .. })
    ));
}

#[test]
fn binary_fails_fast_when_secrets_key_env_is_invalid_or_ambiguous() {
    let scratch = Scratch::new("secrets-binary-startup");
    let data = scratch.open();
    let data_root = data.user().parent().expect("data root");
    let key_file = data_root.with_file_name("startup.key");
    fs::write(&key_file, STANDARD.encode(SAMPLE_KEY)).expect("writes key file");

    let bad_secret = "not-a-valid-secret-key-material-12345";
    let invalid = Command::new(env!("CARGO_BIN_EXE_taverne"))
        .env("TAVERNE_DATA", data_root)
        .env(KEY_ENV, bad_secret)
        .env_remove(KEY_FILE_ENV)
        .output()
        .expect("runs binary");
    let invalid_err = String::from_utf8_lossy(&invalid.stderr);
    assert!(!invalid.status.success(), "{invalid:?}");
    assert!(invalid_err.contains(KEY_ENV), "{invalid_err}");
    assert!(!invalid_err.contains(bad_secret), "{invalid_err}");

    let both = Command::new(env!("CARGO_BIN_EXE_taverne"))
        .env("TAVERNE_DATA", data_root)
        .env(KEY_ENV, STANDARD.encode(SAMPLE_KEY))
        .env(KEY_FILE_ENV, &key_file)
        .output()
        .expect("runs binary");
    let both_err = String::from_utf8_lossy(&both.stderr);
    assert!(!both.status.success(), "{both:?}");
    assert!(both_err.contains(KEY_ENV), "{both_err}");
    assert!(both_err.contains(KEY_FILE_ENV), "{both_err}");
    assert!(
        !both_err.contains(&STANDARD.encode(SAMPLE_KEY)),
        "{both_err}"
    );
}
