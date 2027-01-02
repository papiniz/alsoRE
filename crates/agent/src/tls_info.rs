
use md5::{Digest, Md5};
use std::io::Read;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Default)]
pub struct Hello {
    pub version: u16,
    pub ciphers: Vec<u16>,
    pub extensions: Vec<u16>,
    pub curves: Vec<u16>,
    pub point_formats: Vec<u8>,
    pub sni: Option<String>,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]))
}

fn is_grease(v: u16) -> bool {
    let [hi, lo] = v.to_be_bytes();
    hi == lo && hi & 0x0f == 0x0a
}

fn u16_list(data: &[u8], grease: bool) -> Vec<u16> {
    data.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).filter(|v| grease || !is_grease(*v)).collect()
}

pub fn parse_client_hello(raw: &[u8]) -> Option<Hello> {
    if raw.first()? != &0x16 {
        return None;
    }
    let record_len = u16_at(raw, 3)? as usize;
    let body = raw.get(5..5 + record_len)?;
    if body.first()? != &0x01 {
        return None;
    }
    let hs_len = u32::from_be_bytes([0, *body.get(1)?, *body.get(2)?, *body.get(3)?]) as usize;
    let hello = body.get(4..4 + hs_len)?;

    let mut i = 0;
    let version = u16_at(hello, i)?;
    i += 2 + 32;
    i += 1 + *hello.get(i)? as usize;
    let cipher_len = u16_at(hello, i)? as usize;
    i += 2;
    let ciphers = u16_list(hello.get(i..i + cipher_len)?, false);
    i += cipher_len;
    i += 1 + *hello.get(i)? as usize;

    let mut out = Hello { version, ciphers, ..Hello::default() };
    let Some(ext_total) = u16_at(hello, i) else { return Some(out) };
    i += 2;
    let end = (i + ext_total as usize).min(hello.len());
    while i + 4 <= end {
        let kind = u16_at(hello, i)?;
        let len = u16_at(hello, i + 2)? as usize;
        let data = hello.get(i + 4..i + 4 + len)?;
        if !is_grease(kind) {
            out.extensions.push(kind);
        }
        match kind {
            10 if data.len() >= 2 => out.curves = u16_list(data.get(2..).unwrap_or_default(), false),
            11 if !data.is_empty() => out.point_formats = data.get(1..).unwrap_or_default().to_vec(),
            0 if data.len() >= 5 && data[2] == 0 => {
                let len = u16_at(data, 3)? as usize;
                out.sni = data.get(5..5 + len).and_then(|b| std::str::from_utf8(b).ok()).map(String::from);
            }
            _ => {}
        }
        i += 4 + len;
    }
    Some(out)
}

fn join(values: &[u16]) -> String {
    values.iter().map(u16::to_string).collect::<Vec<_>>().join("-")
}

pub fn ja3_string(h: &Hello) -> String {
    format!("{},{},{},{},{}", h.version, join(&h.ciphers), join(&h.extensions), join(&h.curves), h.point_formats.iter().map(u8::to_string).collect::<Vec<_>>().join("-"))
}

pub fn ja3_hash(h: &Hello) -> String {
    format!("{:x}", Md5::digest(ja3_string(h).as_bytes()))
}

pub fn peek_client_hello(stream: &impl PeekRead) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 8192];
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let n = stream.peek(&mut buf).ok()?;
        if n >= 5 {
            let want = 5 + u16_at(&buf, 3)? as usize;
            if n >= want {
                buf.truncate(n);
                return Some(buf);
            }
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

pub trait PeekRead {
    fn peek(&self, buf: &mut [u8]) -> std::io::Result<usize>;
}

impl PeekRead for std::net::TcpStream {
    fn peek(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        std::net::TcpStream::peek(self, buf)
    }
}

pub fn read_line(stream: &mut impl Read, limit: usize) -> Option<String> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => return (!line.is_empty()).then(|| String::from_utf8_lossy(&line).into_owned()),
            Ok(_) if byte[0] == b'\n' => {
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Some(String::from_utf8_lossy(&line).into_owned());
            }
            Ok(_) => line.push(byte[0]),
            Err(_) => return None,
        }
        if line.len() > limit {
            return Some(String::from_utf8_lossy(&line).into_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn sample_record() -> Vec<u8> {
        let mut hello = Vec::new();
        hello.extend([0x03, 0x03]); // client_version: TLS 1.2
        hello.extend([0u8; 32]); // random
        hello.push(0); // session_id_length
        let ciphers: &[u16] = &[0x0a0a, 0xc02b, 0xc02f, 0x1301];
        hello.extend(((ciphers.len() * 2) as u16).to_be_bytes());
        for c in ciphers {
            hello.extend(c.to_be_bytes());
        }
        hello.extend([1, 0]); // one compression method: null

        let mut extensions = Vec::new();
        let name = b"c2.example";
        let mut sni = Vec::new();
        sni.extend(((name.len() + 3) as u16).to_be_bytes());
        sni.push(0);
        sni.extend((name.len() as u16).to_be_bytes());
        sni.extend(name);
        extensions.extend(0u16.to_be_bytes());
        extensions.extend((sni.len() as u16).to_be_bytes());
        extensions.extend(&sni);

        let curves: &[u16] = &[0x0a0a, 29, 23];
        let mut groups = Vec::new();
        groups.extend(((curves.len() * 2) as u16).to_be_bytes());
        for c in curves {
            groups.extend(c.to_be_bytes());
        }
        extensions.extend(10u16.to_be_bytes());
        extensions.extend((groups.len() as u16).to_be_bytes());
        extensions.extend(&groups);

        let formats: &[u8] = &[0];
        let mut points = vec![formats.len() as u8];
        points.extend(formats);
        extensions.extend(11u16.to_be_bytes());
        extensions.extend((points.len() as u16).to_be_bytes());
        extensions.extend(&points);

        extensions.extend(0x6a6au16.to_be_bytes()); // a GREASE extension, left out of the fingerprint
        extensions.extend(0u16.to_be_bytes());

        hello.extend((extensions.len() as u16).to_be_bytes());
        hello.extend(&extensions);

        let mut handshake = vec![0x01];
        handshake.extend(&(hello.len() as u32).to_be_bytes()[1..]);
        handshake.extend(&hello);

        let mut record = vec![0x16, 0x03, 0x01];
        record.extend((handshake.len() as u16).to_be_bytes());
        record.extend(&handshake);
        record
    }

    #[test]
    fn reads_ciphers_extensions_curves_and_sni_without_grease() {
        let h = parse_client_hello(&sample_record()).unwrap();
        assert_eq!(h.version, 0x0303);
        assert_eq!(h.ciphers, [0xc02b, 0xc02f, 0x1301]);
        assert_eq!(h.extensions, [0, 10, 11]);
        assert_eq!(h.curves, [29, 23]);
        assert_eq!(h.point_formats, [0]);
        assert_eq!(h.sni.as_deref(), Some("c2.example"));
        assert_eq!(ja3_string(&h), "771,49195-49199-4865,0-10-11,29-23,0");
        assert_eq!(ja3_hash(&h).len(), 32);
        assert!(parse_client_hello(&[0x17, 0, 0, 0, 0]).is_none(), "not a handshake record");
        assert!(parse_client_hello(&[0x16, 0, 0, 0, 200]).is_none(), "record shorter than declared");
    }

    #[test]
    fn reads_lines_from_a_stream() {
        let mut data = Cursor::new(b"USER bot\r\nPASS x\nQUIT".to_vec());
        assert_eq!(read_line(&mut data, 4096).as_deref(), Some("USER bot"));
        assert_eq!(read_line(&mut data, 4096).as_deref(), Some("PASS x"));
        assert_eq!(read_line(&mut data, 4096).as_deref(), Some("QUIT"));
        assert_eq!(read_line(&mut data, 4096), None);
    }
}
