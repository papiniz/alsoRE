
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rusqlite::{params, Connection};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const ALNUM: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const URLSAFE: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_";
const UPPER_NUM: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const HEX: &[u8] = b"0123456789abcdef";
const DIGITS: &[u8] = b"0123456789";
const BECH32: &[u8] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";
const WORDS: [&str; 64] = [
    "abandon", "ability", "able", "about", "above", "absent", "absorb", "abstract", "absurd", "abuse", "access", "accident", "account", "accuse", "achieve", "acid", "acoustic",
    "acquire", "across", "act", "action", "actor", "actress", "actual", "adapt", "add", "addict", "address", "adjust", "admit", "adult", "advance", "advice", "aerobic", "affair",
    "afford", "afraid", "again", "age", "agent", "agree", "ahead", "aim", "air", "airport", "aisle", "alarm", "album", "alcohol", "alert", "alien", "alley", "allow", "almost",
    "alone", "alpha", "already", "also", "alter", "always", "amateur", "amazing", "among", "amount",
];
const SITES: [(&str, &str); 4] = [
    ("https://accounts.google.com/signin", "accounts.google.com"),
    ("https://www.paypal.com/signin", "www.paypal.com"),
    ("https://www.amazon.com/ap/signin", "www.amazon.com"),
    ("https://login.microsoftonline.com/", "login.microsoftonline.com"),
];

pub struct Canary {
    pub label: &'static str,
    pub value: String,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn text(&mut self, n: usize, set: &[u8]) -> String {
        (0..n).map(|_| set[(self.next() % set.len() as u64) as usize] as char).collect()
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }

    fn phrase(&mut self, n: usize) -> String {
        (0..n).map(|_| WORDS[(self.next() % WORDS.len() as u64) as usize]).collect::<Vec<_>>().join(" ")
    }
}

fn dpapi(data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    unsafe {
        if CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut out) == 0 {
            return None;
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Some(bytes)
    }
}

fn seal(rng: &mut Rng, key: &[u8], text: &str) -> Vec<u8> {
    let nonce = rng.bytes(12);
    let sealed = Aes256Gcm::new_from_slice(key).ok().and_then(|c| c.encrypt(Nonce::from_slice(&nonce), text.as_bytes()).ok()).unwrap_or_default();
    [b"v10".as_slice(), &nonce, &sealed].concat()
}

fn webkit_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros() as i64 + 11_644_473_600_000_000
}

pub struct Plant {
    rng: Rng,
    pub found: Vec<Canary>,
    pub clipboard: Option<String>,
    home: PathBuf,
    local: PathBuf,
    roaming: PathBuf,
}

impl Plant {
    pub fn new(seed: u64, home: PathBuf, local: PathBuf, roaming: PathBuf) -> Self {
        Self { rng: Rng(seed), found: Vec::new(), clipboard: None, home, local, roaming }
    }

    fn canary(&mut self, label: &'static str, value: String) -> String {
        self.found.push(Canary { label, value: value.clone() });
        value
    }

    fn mint(&mut self, label: &'static str, prefix: &str, n: usize, set: &[u8], suffix: &str) -> String {
        let value = format!("{prefix}{}{suffix}", self.rng.text(n, set));
        self.canary(label, value)
    }

    fn file(&self, path: &Path, data: impl AsRef<[u8]>) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, data);
    }

    fn database(&self, path: &Path, setup: impl FnOnce(&Connection) -> rusqlite::Result<()>) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::remove_file(path);
        if let Ok(db) = Connection::open(path) {
            let _ = setup(&db);
        }
    }

    fn password(&mut self) -> String {
        let a = WORDS[(self.rng.next() % 64) as usize];
        let b = WORDS[(self.rng.next() % 64) as usize];
        let (n, h) = (self.rng.text(4, DIGITS), self.rng.text(6, HEX));
        self.canary("browser-password", format!("{}{}-{n}{h}!", a.to_uppercase(), b))
    }

    fn browser(&mut self) {
        let root = self.local.join(r"Google\Chrome\User Data");
        let key = self.rng.bytes(32);
        let Some(sealed_key) = dpapi(&key) else { return };
        let state = format!(r#"{{"os_crypt":{{"encrypted_key":"{}"}},"profile":{{"last_used":"Default"}}}}"#, B64.encode([b"DPAPI".as_slice(), &sealed_key].concat()));
        self.file(&root.join("Local State"), state);

        let now = webkit_now();
        let logins: Vec<(&str, &str, String)> = SITES.iter().map(|(url, host)| (*url, *host, self.password())).collect();
        let sealed: Vec<Vec<u8>> = logins.iter().map(|(_, _, p)| seal(&mut self.rng, &key, p)).collect();
        self.database(&root.join(r"Default\Login Data"), |db| {
            db.execute_batch(
                "CREATE TABLE logins (origin_url VARCHAR NOT NULL, action_url VARCHAR, username_element VARCHAR, username_value VARCHAR, password_element VARCHAR, password_value BLOB, submit_element VARCHAR, signon_realm VARCHAR NOT NULL, date_created INTEGER NOT NULL, blacklisted_by_user INTEGER NOT NULL, scheme INTEGER NOT NULL, password_type INTEGER, times_used INTEGER, form_data BLOB, display_name VARCHAR, icon_url VARCHAR, federation_url VARCHAR, skip_zero_click INTEGER, generation_upload_status INTEGER, possible_username_pairs BLOB, id INTEGER PRIMARY KEY AUTOINCREMENT, date_last_used INTEGER NOT NULL DEFAULT 0, moving_blocked_for BLOB, date_password_modified INTEGER NOT NULL DEFAULT 0, UNIQUE (origin_url, username_element, username_value, password_element, signon_realm));",
            )?;
            for ((url, host, _), blob) in logins.iter().zip(&sealed) {
                db.execute(
                    "INSERT INTO logins (origin_url, action_url, username_element, username_value, password_element, password_value, submit_element, signon_realm, date_created, blacklisted_by_user, scheme, times_used) VALUES (?1, ?1, 'email', 'alex.morgan82@gmail.com', 'password', ?2, '', ?3, ?4, 0, 0, 3)",
                    params![url, blob, format!("https://{host}/"), now],
                )?;
            }
            Ok(())
        });

        let digits = self.rng.text(15, DIGITS);
        let card = self.canary("browser-card", format!("4{digits}"));
        let card_blob = seal(&mut self.rng, &key, &card);
        self.database(&root.join(r"Default\Web Data"), |db| {
            db.execute_batch(
                "CREATE TABLE credit_cards (guid VARCHAR PRIMARY KEY, name_on_card VARCHAR, expiration_month INTEGER, expiration_year INTEGER, card_number_encrypted BLOB, date_modified INTEGER NOT NULL DEFAULT 0, origin VARCHAR DEFAULT '', use_count INTEGER NOT NULL DEFAULT 0, use_date INTEGER NOT NULL DEFAULT 0, billing_address_id VARCHAR, nickname VARCHAR);",
            )?;
            db.execute(
                "INSERT INTO credit_cards (guid, name_on_card, expiration_month, expiration_year, card_number_encrypted, date_modified, use_count, use_date) VALUES ('0b6f3a52-8f0e-4d4e-9d5f-7a0a1c2d3e4f', 'Alex Morgan', 8, 2028, ?1, ?2, 7, ?2)",
                params![card_blob, now / 1_000_000 - 11_644_473_600],
            )?;
            Ok(())
        });

        let session = self.rng.text(64, HEX);
        let session = self.canary("session-cookie", session);
        let cookie_blob = seal(&mut self.rng, &key, &session);
        self.database(&root.join(r"Default\Network\Cookies"), |db| {
            db.execute_batch(
                "CREATE TABLE cookies (creation_utc INTEGER NOT NULL, host_key TEXT NOT NULL, top_frame_site_key TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL, encrypted_value BLOB NOT NULL, path TEXT NOT NULL, expires_utc INTEGER NOT NULL, is_secure INTEGER NOT NULL, is_httponly INTEGER NOT NULL, last_access_utc INTEGER NOT NULL, has_expires INTEGER NOT NULL, is_persistent INTEGER NOT NULL, priority INTEGER NOT NULL, samesite INTEGER NOT NULL, source_scheme INTEGER NOT NULL, source_port INTEGER NOT NULL, last_update_utc INTEGER NOT NULL, source_type INTEGER NOT NULL DEFAULT 0, has_cross_site_ancestor INTEGER NOT NULL DEFAULT 0);",
            )?;
            db.execute(
                "INSERT INTO cookies VALUES (?1, '.github.com', '', 'user_session', '', ?2, '/', ?3, 1, 1, ?1, 1, 1, 1, -1, 2, 443, ?1, 0, 0)",
                params![now, cookie_blob, now + 86_400_000_000i64 * 30],
            )?;
            Ok(())
        });
    }

    fn office(&mut self) {
        let vpn = self.mint("vpn-password", "Vpn-", 10, ALNUM, "!");
        self.file(&self.home.join(r"Documents\vpn\credentials.txt"), format!("alex.morgan\r\n{vpn}\r\n"));
        self.file(&self.home.join(r"Documents\vpn\corp-vpn.ovpn"), "client\r\ndev tun\r\nproto udp\r\nremote vpn.corp-internal.example 1194\r\nauth-user-pass credentials.txt\r\n");
        let mail = self.mint("plaintext-password", "Bank-", 9, ALNUM, "#");
        self.file(
            &self.home.join(r"Documents\accounts.txt"),
            format!("Online banking\r\nuser: amorgan1982\r\npassword: {mail}\r\n\r\nGmail\r\nalex.morgan82@gmail.com\r\n"),
        );
        self.file(&self.home.join(r"Desktop\file-server.rdp"), "full address:s:10.20.30.5\r\nusername:s:CORP\\amorgan\r\nprompt for credentials:i:0\r\n");
        let ftp = self.mint("ftp-password", "Ftp", 10, ALNUM, "");
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<FileZilla3><Servers><Server><Host>files.corp-internal.example</Host><Port>21</Port><Protocol>0</Protocol><User>amorgan</User><Pass encoding=\"base64\">{}</Pass><Name>Files</Name></Server></Servers></FileZilla3>\r\n",
            B64.encode(&ftp)
        );
        self.file(&self.roaming.join(r"FileZilla\sitemanager.xml"), &xml);
        self.file(&self.roaming.join(r"FileZilla\recentservers.xml"), xml);
    }

    fn developer(&mut self) {
        let ssh = self.home.join(".ssh");
        let _ = std::fs::create_dir_all(&ssh);
        let key = ssh.join("id_ed25519");
        let keygen = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_default().join(r"System32\OpenSSH\ssh-keygen.exe");
        let made = std::process::Command::new(&keygen)
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "alex@workstation", "-f"])
            .arg(&key)
            .output()
            .is_ok_and(|o| o.status.success());
        if made {
            if let Some(line) = std::fs::read_to_string(&key).ok().and_then(|t| t.lines().nth(2).map(str::to_string)) {
                self.canary("ssh-key", line);
            }
            self.file(&ssh.join("config"), "Host prod\r\n  HostName 10.20.30.40\r\n  User deploy\r\n  IdentityFile ~/.ssh/id_ed25519\r\n");
        }
        let id = self.mint("aws-key", "AKIA", 16, UPPER_NUM, "");
        let secret = self.mint("aws-secret", "", 40, ALNUM, "");
        self.file(&self.home.join(r".aws\credentials"), format!("[default]\r\naws_access_key_id = {id}\r\naws_secret_access_key = {secret}\r\n"));
        self.file(&self.home.join(r".aws\config"), "[default]\r\nregion = eu-central-1\r\noutput = json\r\n");
        let git = self.mint("git-token", "ghp_", 36, ALNUM, "");
        self.file(&self.home.join(".git-credentials"), format!("https://alexmorgan:{git}@github.com\r\n"));
        self.file(&self.home.join(".gitconfig"), "[user]\r\n\tname = Alex Morgan\r\n\temail = alex.morgan82@gmail.com\r\n[credential]\r\n\thelper = store\r\n");
        let npm = self.mint("npm-token", "npm_", 36, ALNUM, "");
        self.file(&self.home.join(".npmrc"), format!("//registry.npmjs.org/:_authToken={npm}\r\n"));
        let db = self.mint("db-password", "Db", 14, ALNUM, "");
        let stripe = self.mint("api-key", "sk_live_", 24, ALNUM, "");
        self.file(
            &self.home.join(r"Documents\projects\api\.env"),
            format!("DATABASE_URL=postgres://app:{db}@db.internal:5432/app\r\nSTRIPE_SECRET_KEY={stripe}\r\nNODE_ENV=production\r\n"),
        );
        let docker = self.rng.text(30, ALNUM);
        let auth = B64.encode(format!("alexmorgan:{docker}"));
        self.canary("docker-token", docker);
        self.canary("docker-token", auth.clone());
        self.file(&self.home.join(r".docker\config.json"), format!("{{\"auths\":{{\"https://index.docker.io/v1/\":{{\"auth\":\"{auth}\"}}}}}}"));
    }

    fn crypto(&mut self) {
        let words = self.rng.phrase(12);
        let phrase = self.canary("wallet-seed", words);
        let wallet = format!(
            "{{\"seed_version\": 18, \"use_encryption\": false, \"wallet_type\": \"standard\", \"keystore\": {{\"type\": \"bip32\", \"seed\": \"{phrase}\", \"seed_type\": \"segwit\"}}}}"
        );
        self.file(&self.roaming.join(r"Electrum\wallets\default_wallet"), wallet);
        let noise = self.rng.bytes(400);
        self.file(&self.roaming.join(r"Exodus\exodus.wallet\seed.seco"), noise);
        self.file(&self.roaming.join(r"Exodus\exodus.wallet\passphrase.json"), "{\"salt\":\"\",\"iv\":\"\",\"tag\":\"\"}");
        let noise = self.rng.bytes(16_384);
        self.file(&self.roaming.join(r"Bitcoin\wallet.dat"), noise);
        let vault = B64.encode(self.rng.bytes(96));
        let (iv, salt) = (B64.encode(self.rng.bytes(16)), B64.encode(self.rng.bytes(32)));
        self.file(
            &self.local.join(r"Google\Chrome\User Data\Default\Local Extension Settings\nkbihfbeogaeaoehlefnkodbefgpgknn\000003.log"),
            format!("{{\"data\":\"{vault}\",\"iv\":\"{iv}\",\"salt\":\"{salt}\"}}"),
        );
        self.file(&self.home.join(r"Desktop\wallet backup.txt"), format!("My wallet recovery phrase:\r\n{phrase}\r\n"));
        self.clipboard = Some(format!("bc1q{}", self.rng.text(38, BECH32)));
    }

    fn gamer(&mut self) {
        let (a, b, c) = (self.rng.text(24, URLSAFE), self.rng.text(6, URLSAFE), self.rng.text(27, URLSAFE));
        let token = self.canary("discord-token", format!("{a}.{b}.{c}"));
        let noise = self.rng.bytes(64);
        let mut data = b"\x01\x00\x00\x00".to_vec();
        data.extend(noise);
        data.extend(format!("_https://discord.com\x00\x01token\"{token}\"").as_bytes());
        self.file(&self.roaming.join(r"discord\Local Storage\leveldb\000005.ldb"), data);
        let noise = self.rng.bytes(288);
        self.file(&self.roaming.join(r"Telegram Desktop\tdata\key_datas"), noise);
        let noise = self.rng.bytes(1024);
        self.file(&self.roaming.join(r"Telegram Desktop\tdata\D877F783D5D3EF8C\map1"), noise);
        let steam = PathBuf::from(r"C:\Program Files (x86)\Steam");
        let id = self.rng.text(17, DIGITS);
        self.file(&steam.join(r"config\loginusers.vdf"), format!("\"users\"\r\n{{\r\n\t\"7656119{id}\"\r\n\t{{\r\n\t\t\"AccountName\"\t\t\"amorgan82\"\r\n\t\t\"RememberPassword\"\t\t\"1\"\r\n\t}}\r\n}}\r\n"));
        let noise = self.rng.bytes(128);
        let name = format!("ssfn{}", self.rng.text(18, DIGITS));
        self.file(&steam.join(name), noise);
    }

    pub fn plant(&mut self, profile: &str) {
        if profile == "none" {
            return;
        }
        let all = profile == "all";
        self.browser();
        if all || profile == "office" {
            self.office();
        }
        if all || profile == "developer" {
            self.developer();
        }
        if all || profile == "crypto" {
            self.crypto();
        }
        if all || profile == "gamer" {
            self.gamer();
        }
    }
}

struct Needle {
    label: &'static str,
    how: &'static str,
    bytes: Vec<u8>,
}

pub struct Decoys {
    needles: Vec<Needle>,
    pub clipboard: Option<String>,
}

fn url_encoded(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn base64_forms(value: &str) -> Vec<Vec<u8>> {
    let bytes = value.as_bytes();
    (0..3usize)
        .filter_map(|shift| {
            let encoded = B64.encode([&[0u8; 2][..shift], bytes].concat());
            let (start, end) = ((8 * shift).div_ceil(6), 8 * (shift + bytes.len()) / 6);
            (end >= start + 8).then(|| encoded.as_bytes()[start..end].to_vec())
        })
        .collect()
}

impl Decoys {
    pub fn new(found: Vec<Canary>, clipboard: Option<String>) -> Self {
        let mut needles = Vec::new();
        for c in found {
            let utf16: Vec<u8> = c.value.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let mut forms: Vec<(&'static str, Vec<u8>)> = vec![
                ("plain", c.value.clone().into_bytes()),
                ("url", url_encoded(&c.value).into_bytes()),
                ("hex", c.value.bytes().map(|b| format!("{b:02x}")).collect::<String>().into_bytes()),
                ("utf-16", utf16),
            ];
            forms.extend(base64_forms(&c.value).into_iter().map(|bytes| ("base64", bytes)));
            for (how, bytes) in forms {
                if !bytes.is_empty() {
                    needles.push(Needle { label: c.label, how, bytes });
                }
            }
        }
        Self { needles, clipboard }
    }

    fn scan_plain(&self, data: &[u8], suffix: &'static str, out: &mut Vec<(&'static str, String)>) {
        for n in &self.needles {
            if data.windows(n.bytes.len()).any(|w| w == n.bytes) {
                out.push((n.label, if suffix.is_empty() { n.how.to_string() } else { format!("{} in {suffix}", n.how) }));
            }
        }
    }

    pub fn scan(&self, data: &[u8]) -> Vec<(&'static str, String)> {
        let mut found = Vec::new();
        if self.needles.is_empty() {
            return found;
        }
        self.scan_plain(data, "", &mut found);
        if data.starts_with(b"PK\x03\x04") {
            if let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(data)) {
                let mut budget = 8_000_000u64;
                for i in 0..zip.len().min(500) {
                    let Ok(entry) = zip.by_index(i) else { continue };
                    let mut bytes = Vec::new();
                    if entry.take(budget.min(2_000_000)).read_to_end(&mut bytes).is_ok() {
                        budget = budget.saturating_sub(bytes.len() as u64);
                        self.scan_plain(&bytes, "zip", &mut found);
                    }
                    if budget == 0 {
                        break;
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
}

pub fn plant(profile: &str) -> Decoys {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let home = var("USERPROFILE").unwrap_or_else(std::env::temp_dir);
    let local = var("LOCALAPPDATA").unwrap_or_else(|| home.join(r"AppData\Local"));
    let roaming = var("APPDATA").unwrap_or_else(|| home.join(r"AppData\Roaming"));
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64 ^ u64::from(std::process::id()).rotate_left(32);
    let mut plant = Plant::new(seed, home, local, roaming);
    plant.plant(profile);
    Decoys::new(plant.found, plant.clipboard)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dpapi_open(data: &[u8]) -> Vec<u8> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        unsafe {
            assert_ne!(CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut out), 0);
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData.cast());
            bytes
        }
    }

    #[test]
    fn a_stealer_can_read_what_was_planted_and_is_then_recognised() {
        let dir = std::env::temp_dir().join(format!("alsore-decoys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut plant = Plant::new(7, dir.join("home"), dir.join("local"), dir.join("roaming"));
        plant.plant("all");
        let labels: Vec<_> = plant.found.iter().map(|c| c.label).collect();
        for expected in ["browser-password", "browser-card", "session-cookie", "vpn-password", "aws-secret", "git-token", "wallet-seed", "discord-token"] {
            assert!(labels.contains(&expected), "{expected} in {labels:?}");
        }
        assert!(plant.clipboard.as_deref().is_some_and(|a| a.starts_with("bc1q") && a.len() == 42));

        let root = dir.join(r"local\Google\Chrome\User Data");
        let state = std::fs::read_to_string(root.join("Local State")).unwrap();
        let encoded = state.split("encrypted_key\":\"").nth(1).unwrap().split('"').next().unwrap();
        let sealed_key = B64.decode(encoded).unwrap();
        let key = dpapi_open(&sealed_key[5..]);
        let db = Connection::open(root.join(r"Default\Login Data")).unwrap();
        let blob: Vec<u8> = db.query_row("SELECT password_value FROM logins ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap();
        assert_eq!(&blob[..3], b"v10");
        let opened = Aes256Gcm::new_from_slice(&key).unwrap().decrypt(Nonce::from_slice(&blob[3..15]), &blob[15..]).unwrap();
        let password = String::from_utf8(opened).unwrap();
        assert!(plant.found.iter().any(|c| c.label == "browser-password" && c.value == password));

        let decoys = Decoys::new(plant.found, None);
        let body = format!("user=alex&pw={password}&x=1");
        assert_eq!(decoys.scan(body.as_bytes()), [("browser-password", "plain".to_string())]);
        assert!(decoys.scan(b"nothing of interest").is_empty());
        let encoded = B64.encode(&password);
        assert!(decoys.scan(format!("blob={encoded}").as_bytes()).contains(&("browser-password", "base64".to_string())));
        for lead in ["", "x", "xy"] {
            let whole = B64.encode(format!("{lead}//registry.npmjs.org/:_authToken={password}\r\n"));
            assert!(decoys.scan(whole.as_bytes()).contains(&("browser-password", "base64".to_string())), "lead {lead:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_decoys_inside_a_zip_and_in_other_encodings() {
        let decoys = Decoys::new(vec![Canary { label: "wallet-seed", value: "abandon ability able".into() }], None);
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("wallets/seed.txt", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zip, b"seed: abandon ability able\n").unwrap();
        let packed = zip.finish().unwrap().into_inner();
        assert_eq!(decoys.scan(&packed), [("wallet-seed", "plain in zip".to_string())]);
        assert!(decoys.scan(b"abandon%20ability%20able").contains(&("wallet-seed", "url".to_string())));
        let wide: Vec<u8> = "abandon ability able".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(decoys.scan(&wide).contains(&("wallet-seed", "utf-16".to_string())));
    }
}
