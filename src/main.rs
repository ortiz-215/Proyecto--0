use hosted_kit::serde_json::{json, Value};
use hosted_kit::tiny_http::{Header, Method, Request, Response, Server};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const REF_DATE_OFFSET: u64 = 978_307_200; // 1970 -> 2001 (Swift Date reference date)

#[derive(Clone)]
struct KeyRec {
    key: String,
    tier: String,
    username: String,
    note: String,
    created_at: u64,
    expires_at: u64,
    active: bool,
    uses: u64,
    last_used: u64,
}

impl KeyRec {
    fn to_json(&self) -> Value {
        json!({
            "key": self.key, "tier": self.tier, "username": self.username, "note": self.note,
            "created_at": self.created_at, "expires_at": self.expires_at, "active": self.active,
            "uses": self.uses, "last_used": self.last_used
        })
    }
    fn from_json(v: &Value) -> Option<KeyRec> {
        Some(KeyRec {
            key: v.get("key")?.as_str()?.to_string(),
            tier: v.get("tier").and_then(|x| x.as_str()).unwrap_or("vip").to_string(),
            username: v.get("username").and_then(|x| x.as_str()).unwrap_or("reborn").to_string(),
            note: v.get("note").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            created_at: v.get("created_at").and_then(|x| x.as_u64()).unwrap_or(0),
            expires_at: v.get("expires_at").and_then(|x| x.as_u64()).unwrap_or(0),
            active: v.get("active").and_then(|x| x.as_bool()).unwrap_or(true),
            uses: v.get("uses").and_then(|x| x.as_u64()).unwrap_or(0),
            last_used: v.get("last_used").and_then(|x| x.as_u64()).unwrap_or(0),
        })
    }
}

struct State {
    keys: HashMap<String, KeyRec>,
    admin_token: String,
    admin_password: String,
    data_dir: PathBuf,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn hex_of(bytes: &[u8]) -> String {
    let mut s = String::new();
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn sha256_hex(s: &str) -> String {
    use hosted_kit::sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    hex_of(&h.finalize())
}

fn rand_bytes(n: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut ctr: u64 = 0;
    while out.len() < n {
        ctr += 1;
        let seed = format!("{}:{}:{}:{}", now(), std::process::id(), ctr, n);
        out.extend_from_slice(sha256_hex(&seed).as_bytes());
    }
    out.truncate(n);
    out
}

fn rand_key() -> String {
    const ALPH: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let bytes = rand_bytes(20);
    let mut s = String::from("SXNT");
    for i in 0..5 {
        s.push('-');
        for j in 0..4 {
            s.push(ALPH[(bytes[i * 4 + j] as usize) % ALPH.len()] as char);
        }
    }
    s
}

fn json_resp(v: Value, code: u16) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(v.to_string())
        .with_status_code(code)
        .with_header(Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]).unwrap())
        .with_header(Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap())
        .with_header(Header::from_bytes(&b"Access-Control-Allow-Headers"[..], &b"Content-Type, Authorization, X-Client-Token"[..]).unwrap())
        .with_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap())
}

fn text_resp(body: String, code: u16, ctype: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(body)
        .with_status_code(code)
        .with_header(Header::from_bytes(&b"Content-Type"[..], ctype.as_bytes()).unwrap())
        .with_header(Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap())
}

fn header_of(req: &Request, name: &str) -> String {
    for h in req.headers() {
        if h.field.as_str().as_str().eq_ignore_ascii_case(name) {
            return h.value.as_str().to_string();
        }
    }
    String::new()
}

fn body_string(req: &mut Request) -> String {
    let mut s = String::new();
    let _ = req.as_reader().read_to_string(&mut s);
    s
}

fn save_state(st: &State) {
    let mut list: Vec<Value> = st.keys.values().map(|k| k.to_json()).collect();
    list.sort_by(|a, b| b["created_at"].as_u64().unwrap_or(0).cmp(&a["created_at"].as_u64().unwrap_or(0)));
    let _ = fs::write(st.data_dir.join("keys.json"), json!({"keys": list}).to_string());
}

fn load_keys(data_dir: &PathBuf) -> HashMap<String, KeyRec> {
    let mut m = HashMap::new();
    if let Ok(txt) = fs::read_to_string(data_dir.join("keys.json")) {
        if let Ok(v) = hosted_kit::serde_json::from_str::<Value>(&txt) {
            if let Some(arr) = v.get("keys").and_then(|k| k.as_array()) {
                for it in arr {
                    if let Some(r) = KeyRec::from_json(it) {
                        m.insert(r.key.clone(), r);
                    }
                }
            }
        }
    }
    m
}

fn is_admin(st: &State, req: &Request) -> bool {
    let t = header_of(req, "Authorization");
    let t = t.trim_start_matches("Bearer ").trim().to_string();
    !t.is_empty() && t == st.admin_token
}

fn route(req: &mut Request, st: Arc<Mutex<State>>) -> Response<std::io::Cursor<Vec<u8>>> {
    let method = req.method().clone();
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("").to_string();

    if method == Method::Options {
        return text_resp(String::new(), 204, "text/plain");
    }

    // ---------- API used by the app ----------
    if path == "/api/licenses/verify-by-key" {
        let body = body_string(req);
        let v: Value = hosted_kit::serde_json::from_str(&body).unwrap_or(json!({}));
        let key = v.get("key").and_then(|x| x.as_str()).unwrap_or("").trim().to_uppercase();
        let mut st = st.lock().unwrap();
        if let Some(rec) = st.keys.get_mut(&key) {
            if !rec.active {
                return json_resp(json!({"valid": false, "reason": "revoked"}), 200);
            }
            if rec.expires_at != 0 && rec.expires_at < now() {
                return json_resp(json!({"valid": false, "reason": "expired"}), 200);
            }
            rec.uses += 1;
            rec.last_used = now();
            let expiry_ref: f64 = if rec.expires_at == 0 {
                1.0e15
            } else {
                rec.expires_at.saturating_sub(REF_DATE_OFFSET) as f64
            };
            let out = json!({
                "valid": true,
                "username": rec.username,
                "expiryTimestamp": expiry_ref,
                "tier": rec.tier,
                "rawKey": rec.key,
                "rememberMe": true
            });
            save_state(&st);
            return json_resp(out, 200);
        }
        return json_resp(json!({"valid": false, "reason": "not_found"}), 200);
    }

    if path == "/api/patches/catalog" || path == "/api/patches/manifest" {
        let fname = if path.ends_with("catalog") { "catalog.json" } else { "manifest.json" };
        let p = st.lock().unwrap().data_dir.join("patches").join(fname);
        return match fs::read_to_string(&p) {
            Ok(t) => text_resp(t, 200, "application/json; charset=utf-8"),
            Err(_) => json_resp(json!({"patches": []}), 200),
        };
    }

    if let Some(name) = path.strip_prefix("/api/patches/files/") {
        let name = name.replace("%20", " ");
        let p = st.lock().unwrap().data_dir.join("patches").join("files").join(&name);
        return match fs::read(&p) {
            Ok(bytes) => Response::from_data(bytes)
                .with_status_code(200)
                .with_header(Header::from_bytes(&b"Content-Type"[..], &b"application/octet-stream"[..]).unwrap()),
            Err(_) => json_resp(json!({"error": "not_found"}), 404),
        };
    }

    // ---------- admin panel ----------
    if path == "/" || path == "/admin" || path == "/admin/" {
        return text_resp(include_str!("panel.html").to_string(), 200, "text/html; charset=utf-8");
    }

    if path == "/admin/api/login" && method == Method::Post {
        let body = body_string(req);
        let v: Value = hosted_kit::serde_json::from_str(&body).unwrap_or(json!({}));
        let pass = v.get("password").and_then(|x| x.as_str()).unwrap_or("");
        let st = st.lock().unwrap();
        if pass == st.admin_password {
            return json_resp(json!({"ok": true, "token": st.admin_token}), 200);
        }
        return json_resp(json!({"ok": false, "error": "bad_password"}), 401);
    }

    if path.starts_with("/admin/api/") {
        if !is_admin(&st.lock().unwrap(), req) {
            return json_resp(json!({"ok": false, "error": "unauthorized"}), 401);
        }
        if path == "/admin/api/keys" && method == Method::Get {
            let st = st.lock().unwrap();
            let mut list: Vec<&KeyRec> = st.keys.values().collect();
            list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            let arr: Vec<Value> = list.iter().map(|k| k.to_json()).collect();
            return json_resp(json!({"ok": true, "keys": arr}), 200);
        }
        if path == "/admin/api/keys" && method == Method::Post {
            let body = body_string(req);
            let v: Value = hosted_kit::serde_json::from_str(&body).unwrap_or(json!({}));
            let count = v.get("count").and_then(|x| x.as_u64()).unwrap_or(1).min(500);
            let tier = v.get("tier").and_then(|x| x.as_str()).unwrap_or("vip").to_string();
            let days = v.get("days").and_then(|x| x.as_u64()).unwrap_or(30);
            let username = v.get("username").and_then(|x| x.as_str()).unwrap_or("reborn").to_string();
            let note = v.get("note").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let mut st = st.lock().unwrap();
            let mut out = Vec::new();
            for _ in 0..count {
                let mut k = rand_key();
                while st.keys.contains_key(&k) {
                    k = rand_key();
                }
                st.keys.insert(k.clone(), KeyRec {
                    key: k.clone(), tier: tier.clone(), username: username.clone(), note: note.clone(),
                    created_at: now(),
                    expires_at: if days == 0 { 0 } else { now() + days * 86400 },
                    active: true, uses: 0, last_used: 0,
                });
                out.push(k);
            }
            save_state(&st);
            return json_resp(json!({"ok": true, "keys": out}), 200);
        }
        if path == "/admin/api/keys/revoke" && method == Method::Post {
            let body = body_string(req);
            let v: Value = hosted_kit::serde_json::from_str(&body).unwrap_or(json!({}));
            let key = v.get("key").and_then(|x| x.as_str()).unwrap_or("").to_uppercase();
            let mut st = st.lock().unwrap();
            if let Some(r) = st.keys.get_mut(&key) {
                r.active = !r.active;
                let active = r.active;
                save_state(&st);
                return json_resp(json!({"ok": true, "active": active}), 200);
            }
            return json_resp(json!({"ok": false, "error": "not_found"}), 404);
        }
        if path == "/admin/api/keys/delete" && method == Method::Post {
            let body = body_string(req);
            let v: Value = hosted_kit::serde_json::from_str(&body).unwrap_or(json!({}));
            let key = v.get("key").and_then(|x| x.as_str()).unwrap_or("").to_uppercase();
            let mut st = st.lock().unwrap();
            let removed = st.keys.remove(&key).is_some();
            save_state(&st);
            return json_resp(json!({"ok": removed}), 200);
        }
        if path == "/admin/api/stats" && method == Method::Get {
            let st = st.lock().unwrap();
            let total = st.keys.len();
            let active = st.keys.values().filter(|k| k.active && (k.expires_at == 0 || k.expires_at > now())).count();
            let uses: u64 = st.keys.values().map(|k| k.uses).sum();
            return json_resp(json!({"ok": true, "total": total, "active": active, "uses": uses}), 200);
        }
        return json_resp(json!({"ok": false, "error": "not_found"}), 404);
    }

    json_resp(json!({"error": "not_found"}), 404)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let data_dir = PathBuf::from(std::env::var("DATA_DIR").unwrap_or_else(|_| "./data".into()));
    let _ = fs::create_dir_all(&data_dir);
    let _ = fs::create_dir_all(data_dir.join("patches").join("files"));

    let keys = load_keys(&data_dir);
    let admin_password = std::env::var("ADMIN_PASSWORD").unwrap_or_else(|_| "cambia-esta-clave".into());
    let admin_token = sha256_hex(&format!("{}:{}", admin_password, hex_of(&rand_bytes(16))));

    let st = Arc::new(Mutex::new(State { keys, admin_token, admin_password, data_dir }));

    if args.len() > 1 && args[1] == "--selftest" {
        let k = rand_key();
        let rec = KeyRec { key: k.clone(), tier: "vip".into(), username: "reborn".into(), note: "".into(), created_at: now(), expires_at: now() + 86400, active: true, uses: 0, last_used: 0 };
        println!("SELFTEST ok key={} json={}", k, rec.to_json());
        return;
    }

    println!("reborn-key-server listening on 0.0.0.0:{}", port);
    let srv = Server::http(format!("0.0.0.0:{}", port)).unwrap();
    for mut req in srv.incoming_requests() {
        let resp = route(&mut req, st.clone());
        let _ = req.respond(resp);
    }
}
