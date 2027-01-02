use crate::decoys::Decoys;
use crate::tls_info;
use crate::trace::Sink;
use anyhow::{anyhow, Context, Result};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use re_events::Event;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub const ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 77, 0, 2);
const LIMIT: usize = 256 * 1024;

pub fn dns_reply(query: &[u8]) -> Option<Vec<u8>> {
    if query.len() < 17 || query[2] & 0x80 != 0 {
        return None;
    }
    let mut end = 12;
    while *query.get(end)? != 0 {
        end += 1 + *query.get(end)? as usize;
    }
    let question_end = end + 5;
    let kind = u16::from_be_bytes([*query.get(end + 1)?, *query.get(end + 2)?]);
    let answers = u8::from(kind == 1);
    let mut out = vec![query[0], query[1], 0x81, 0x80, 0, 1, 0, answers, 0, 0, 0, 0];
    out.extend_from_slice(query.get(12..question_end)?);
    if kind == 1 {
        out.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 30, 0, 4]);
        out.extend_from_slice(&ADDRESS.octets());
    }
    Some(out)
}

pub struct Request {
    pub method: String,
    pub path: String,
    pub host: String,
    pub headers: String,
    pub length: usize,
}

pub fn parse_head(data: &[u8]) -> Option<(Request, usize)> {
    let end = data.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let head = String::from_utf8_lossy(&data[..end]);
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let (method, path, version) = (first.next()?, first.next()?, first.next()?);
    if !version.starts_with("HTTP/") {
        return None;
    }
    let mut request = Request { method: method.into(), path: path.into(), host: String::new(), headers: String::new(), length: 0 };
    for line in lines.filter(|l| !l.is_empty()) {
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        match name.to_ascii_lowercase().as_str() {
            "host" => request.host = value.trim().into(),
            "content-length" => request.length = value.trim().parse().unwrap_or(0),
            _ => {}
        }
        request.headers.push_str(line);
        request.headers.push('\n');
    }
    Some((request, end))
}

pub fn preview(data: &[u8]) -> String {
    let shown = &data[..data.len().min(4096)];
    let readable = shown.iter().filter(|&&b| b == b'\n' || b == b'\r' || b == b'\t' || (32..127).contains(&b) || b >= 0xc2).count();
    if readable * 10 >= shown.len() * 9 {
        String::from_utf8_lossy(shown).into_owned()
    } else {
        shown.iter().take(512).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
    }
}

fn hits(decoys: &Decoys, sink: &Sink, from: u16, data: &[u8]) {
    for (label, how) in decoys.scan(data) {
        sink.send(Event::Hit { ms: sink.ms(), from, label: label.into(), how });
    }
}

fn serve(stream: &mut (impl Read + Write), sink: &Sink, decoys: &Decoys, from: u16, tls: bool, port: u16, ip: String) {
    let mut data = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let done = parse_head(&data).is_some_and(|(r, head)| data.len() >= head + r.length.min(LIMIT));
        if done || data.len() >= LIMIT {
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => data.extend_from_slice(&chunk[..n]),
        }
    }
    if data.is_empty() {
        return;
    }
    hits(decoys, sink, from, &data);
    if let Some((request, head)) = parse_head(&data) {
        let body = &data[head.min(data.len())..];
        let host = if request.host.is_empty() { ip } else { request.host };
        let url = format!("{}://{}{}", if tls { "https" } else { "http" }, host, request.path);
        sink.send(Event::Http {
            ms: sink.ms(),
            pid: 0,
            from,
            tls,
            method: request.method,
            url,
            headers: request.headers,
            body: preview(body),
            size: body.len() as u64,
        });
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
    } else {
        sink.send(Event::Raw { ms: sink.ms(), pid: 0, from, ip, port, data: preview(&data), size: data.len() as u64 });
        let _ = stream.write_all(b"220 OK\r\n");
    }
}

struct Leaves {
    issuer: Issuer<'static, KeyPair>,
    ca: rustls::pki_types::CertificateDer<'static>,
    known: Mutex<HashMap<String, Arc<CertifiedKey>>>,
}

impl std::fmt::Debug for Leaves {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Leaves")
    }
}

impl Leaves {
    fn new() -> Result<(Self, String)> {
        let key = KeyPair::generate()?;
        let mut params = CertificateParams::new(Vec::<String>::new())?;
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.distinguished_name.push(DnType::CommonName, "Global Trust Root R3");
        let cert = params.self_signed(&key)?;
        let pem = cert.pem();
        let ca = cert.der().clone();
        Ok((Self { issuer: Issuer::new(params, key), ca, known: Mutex::default() }, pem))
    }

    fn leaf(&self, name: &str) -> Result<Arc<CertifiedKey>> {
        let mut known = self.known.lock().map_err(|_| anyhow!("lock"))?;
        if let Some(found) = known.get(name) {
            return Ok(found.clone());
        }
        let key = KeyPair::generate()?;
        let mut params = CertificateParams::new(vec![name.to_string()])?;
        params.distinguished_name.push(DnType::CommonName, name);
        let cert = params.signed_by(&key, &self.issuer)?;
        let private = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key.serialize_der()));
        let signer = rustls::crypto::ring::sign::any_supported_type(&private)?;
        let made = Arc::new(CertifiedKey::new(vec![cert.der().clone(), self.ca.clone()], signer));
        if known.len() < 500 {
            known.insert(name.to_string(), made.clone());
        }
        Ok(made)
    }
}

impl ResolvesServerCert for Leaves {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.leaf(hello.server_name().unwrap_or("localhost")).ok()
    }
}

pub struct Internet {
    sink: Sink,
    tls: Arc<rustls::ServerConfig>,
    decoys: Arc<Decoys>,
    ports: Mutex<HashSet<u16>>,
    pub certificate: String,
}

impl Internet {
    pub fn new(sink: Sink, decoys: Arc<Decoys>) -> Result<Arc<Self>> {
        let (leaves, certificate) = Leaves::new()?;
        let tls = rustls::ServerConfig::builder_with_provider(Arc::new({
                #[allow(deprecated)]
                let provider = rustls::crypto::ring::default_provider();
                provider
            }))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(leaves));
        Ok(Arc::new(Self { sink, tls: Arc::new(tls), decoys, ports: Mutex::default(), certificate }))
    }

    pub fn start(self: &Arc<Self>) -> Result<()> {
        let dns = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 53)).context("DNS port")?;
        thread::spawn(move || {
            let mut buf = [0u8; 1500];
            loop {
                let Ok((n, from)) = dns.recv_from(&mut buf) else { continue };
                if let Some(reply) = dns_reply(&buf[..n]) {
                    let _ = dns.send_to(&reply, from);
                }
            }
        });
        for port in [21, 25, 80, 443, 587, 1337, 4444, 5000, 6667, 8000, 8080, 8443, 9001] {
            self.listen(port);
        }
        Ok(())
    }

    pub fn listen(self: &Arc<Self>, port: u16) {
        if port == 0 || matches!(port, 53 | 135 | 139 | 445 | 3389 | 5357) || port >= 49152 {
            return;
        }
        let mut ports = self.ports.lock().unwrap_or_else(|e| e.into_inner());
        if ports.len() >= 64 || !ports.insert(port) {
            return;
        }
        let Ok(listener) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) else { return };
        let internet = self.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let internet = internet.clone();
                thread::spawn(move || internet.accept(stream, port));
            }
        });
    }

    fn accept(&self, mut stream: TcpStream, port: u16) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
        let ip = stream.local_addr().map(|a| a.ip().to_string()).unwrap_or_default();
        let from = stream.peer_addr().map(|a| a.port()).unwrap_or(0);
        match port {
            25 | 587 => return smtp(&mut stream, &self.sink, &self.decoys, from, &ip),
            21 => return ftp(&mut stream, &self.sink, &self.decoys, from, &ip),
            6667 => {
                let _ = stream.write_all(b"220 ready\r\n");
            }
            _ => {}
        }
        if let Some(raw) = tls_info::peek_client_hello(&stream) {
            let hello = tls_info::parse_client_hello(&raw);
            let ja3 = hello.as_ref().map(tls_info::ja3_hash).unwrap_or_default();
            let sni = hello.and_then(|h| h.sni);
            let Ok(session) = rustls::ServerConnection::new(self.tls.clone()) else { return };
            let mut secure = rustls::StreamOwned::new(session, stream);
            let completed = secure.conn.complete_io(&mut secure.sock).is_ok();
            self.sink.send(Event::Tls { ms: self.sink.ms(), from, ja3, sni, completed });
            if completed {
                serve(&mut secure, &self.sink, &self.decoys, from, true, port, ip);
                secure.conn.send_close_notify();
                let _ = secure.flush();
            }
        } else {
            serve(&mut stream, &self.sink, &self.decoys, from, false, port, ip);
        }
    }
}

fn log_line(sink: &Sink, decoys: &Decoys, from: u16, ip: &str, port: u16, line: &str) {
    hits(decoys, sink, from, line.as_bytes());
    sink.send(Event::Raw { ms: sink.ms(), pid: 0, from, ip: ip.to_string(), port, data: line.to_string(), size: line.len() as u64 });
}

fn smtp(stream: &mut TcpStream, sink: &Sink, decoys: &Decoys, from: u16, ip: &str) {
    let _ = stream.write_all(b"220 mail.local ESMTP\r\n");
    let mut mail_from = String::new();
    let mut to = Vec::new();
    while let Some(line) = tls_info::read_line(stream, LIMIT) {
        let upper = line.trim().to_ascii_uppercase();
        log_line(sink, decoys, from, ip, 25, &line);
        let reply: &[u8] = if upper.starts_with("EHLO") || upper.starts_with("HELO") {
            b"250 mail.local, pleased to meet you\r\n"
        } else if upper.starts_with("MAIL FROM") {
            mail_from = line;
            b"250 OK\r\n"
        } else if upper.starts_with("RCPT TO") {
            to.push(line);
            b"250 OK\r\n"
        } else if upper.starts_with("DATA") {
            let _ = stream.write_all(b"354 Start mail input; end with <CRLF>.<CRLF>\r\n");
            let mut body = String::new();
            while let Some(line) = tls_info::read_line(stream, LIMIT) {
                if line == "." {
                    break;
                }
                body.push_str(line.strip_prefix('.').unwrap_or(&line));
                body.push('\n');
                if body.len() > LIMIT {
                    break;
                }
            }
            hits(decoys, sink, from, body.as_bytes());
            sink.send(Event::Http {
                ms: sink.ms(),
                pid: 0,
                from,
                tls: false,
                method: "DATA".into(),
                url: format!("smtp://{ip}/{}", to.join(",")),
                headers: mail_from.clone(),
                body: preview(body.as_bytes()),
                size: body.len() as u64,
            });
            b"250 OK: queued\r\n"
        } else if upper.starts_with("QUIT") {
            let _ = stream.write_all(b"221 Bye\r\n");
            break;
        } else if upper.starts_with("STARTTLS") {
            b"454 TLS not available\r\n"
        } else {
            b"250 OK\r\n"
        };
        let _ = stream.write_all(reply);
    }
}

fn ftp(stream: &mut TcpStream, sink: &Sink, decoys: &Decoys, from: u16, ip: &str) {
    let _ = stream.write_all(b"220 Microsoft FTP Service\r\n");
    while let Some(line) = tls_info::read_line(stream, 4096) {
        let upper = line.trim().to_ascii_uppercase();
        log_line(sink, decoys, from, ip, 21, &line);
        let reply: &[u8] = if upper.starts_with("USER") {
            b"331 Password required\r\n"
        } else if upper.starts_with("PASS") {
            b"230 Logged in\r\n"
        } else if upper.starts_with("SYST") {
            b"215 UNIX Type: L8\r\n"
        } else if upper.starts_with("PWD") {
            b"257 \"/\" is current directory\r\n"
        } else if upper.starts_with("TYPE") {
            b"200 Type set\r\n"
        } else if upper.starts_with("CWD") {
            b"250 Directory changed\r\n"
        } else if upper.starts_with("QUIT") {
            let _ = stream.write_all(b"221 Bye\r\n");
            break;
        } else {
            b"502 Command not implemented\r\n"
        };
        let _ = stream.write_all(reply);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_a_questions_with_our_address() {
        let mut query = vec![0xab, 0xcd, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        query.extend_from_slice(b"\x02c2\x07example\x00\x00\x01\x00\x01");
        let reply = dns_reply(&query).unwrap();
        assert_eq!(&reply[..2], &[0xab, 0xcd]);
        assert_eq!(reply[7], 1);
        assert_eq!(&reply[reply.len() - 4..], &ADDRESS.octets());
        let end = query.len();
        query[end - 3] = 28;
        assert_eq!(dns_reply(&query).unwrap()[7], 0);
        assert!(dns_reply(&[0; 5]).is_none());
        assert!(dns_reply(b"\x00\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x3fshort").is_none());
    }

    #[test]
    fn reads_a_request_head_and_previews_bodies() {
        let (r, head) = parse_head(b"POST /gate.php HTTP/1.1\r\nHost: c2.example\r\nContent-Length: 3\r\n\r\nabc").unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str(), r.host.as_str(), r.length), ("POST", "/gate.php", "c2.example", 3));
        assert!(r.headers.contains("Host: c2.example"));
        assert!(head > 0 && parse_head(b"USER bot\r\n\r\n").is_none());
        assert_eq!(preview(b"id=7&os=win"), "id=7&os=win");
        assert_eq!(preview(&[0, 1, 2, 255]), "00 01 02 FF");
    }
}
