use crate::config::Protocol;

pub fn detect_protocol(prefix: &[u8]) -> Option<Protocol> {
    if prefix.starts_with(b"SSH-") {
        return Some(Protocol::Ssh);
    }
    if looks_like_tls_client_hello(prefix) {
        return Some(Protocol::Tls);
    }
    if looks_like_http(prefix) {
        return Some(Protocol::Http);
    }
    None
}

/// Check if the data looks like a TLS ClientHello message.
/// TLS Record: ContentType(1) = 0x16 (Handshake), Version(2), Length(2)
/// Handshake: HandshakeType(1) = 0x01 (ClientHello)
fn looks_like_tls_client_hello(data: &[u8]) -> bool {
    if data.len() < 6 {
        return false;
    }
    // ContentType: Handshake (0x16)
    if data[0] != 0x16 {
        return false;
    }
    // Version: major must be 0x03 (SSLv3/TLS), minor is flexible for future compatibility
    // TLS 1.0=0x0301, 1.1=0x0302, 1.2=0x0303, 1.3 uses 0x0301 in record layer
    if data[1] != 0x03 {
        return false;
    }
    // HandshakeType: ClientHello (0x01)
    data[5] == 0x01
}

fn looks_like_http(prefix: &[u8]) -> bool {
    if prefix.is_empty() {
        return false;
    }

    // HTTP/2 connection preface (client speaks first for h2c).
    if prefix.starts_with(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n") {
        return true;
    }

    // HTTP/1.x request line begins with an uppercase method token and a space.
    // Methods are case-sensitive in the common ecosystem; be strict to avoid false positives.
    const METHODS: [&[u8]; 9] = [
        b"GET ",
        b"POST ",
        b"PUT ",
        b"DELETE ",
        b"HEAD ",
        b"OPTIONS ",
        b"PATCH ",
        b"CONNECT ",
        b"TRACE ",
    ];
    METHODS.iter().any(|m| prefix.starts_with(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_ssh_banner() {
        assert_eq!(detect_protocol(b"SSH-2.0-OpenSSH_9.6\r\n"), Some(Protocol::Ssh));
    }

    #[test]
    fn detects_http1_get() {
        assert_eq!(
            detect_protocol(b"GET / HTTP/1.1\r\nHost: example\r\n\r\n"),
            Some(Protocol::Http)
        );
    }

    #[test]
    fn detects_http2_preface() {
        assert_eq!(
            detect_protocol(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n"),
            Some(Protocol::Http)
        );
    }

    #[test]
    fn detects_tls_client_hello() {
        // TLS 1.0 ClientHello: ContentType=0x16, Version=0x0301, then handshake type=0x01
        assert_eq!(
            detect_protocol(b"\x16\x03\x01\x00\x05\x01\x00\x00\x00\x00"),
            Some(Protocol::Tls)
        );
        // TLS 1.2 ClientHello
        assert_eq!(
            detect_protocol(b"\x16\x03\x03\x00\x05\x01\x00\x00\x00\x00"),
            Some(Protocol::Tls)
        );
    }

    #[test]
    fn unknown_protocol_none() {
        assert_eq!(detect_protocol(b""), None);
        assert_eq!(detect_protocol(b"ssh-2.0-not-uppercase\r\n"), None);
        // Not a ClientHello (handshake type != 0x01)
        assert_eq!(detect_protocol(b"\x16\x03\x01\x00\x05\x02\x00\x00\x00\x00"), None);
    }
}

