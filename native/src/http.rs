//! Minimal HTTPS GET client backed by Windows' WinHTTP. Keeps TLS, proxy and timeouts in the
//! OS without pulling reqwest/tokio into the native binary.

use std::ffi::c_void;

use windows::{
    core::{w, PCWSTR},
    Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    },
};

const MAX_BODY: usize = 2 * 1024 * 1024;
const INTERNET_DEFAULT_HTTPS_PORT: u16 = 443;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    Timeout,
    Network(String),
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_error(ctx: &str) -> HttpError {
    let err = windows::core::Error::from_thread();
    if err.code().0 as u32 == ERROR_WINHTTP_TIMEOUT || (err.code().0 as u32 & 0xFFFF) == ERROR_WINHTTP_TIMEOUT {
        HttpError::Timeout
    } else {
        HttpError::Network(format!("{ctx}: {err}"))
    }
}

/// Percent-encode `params` (RFC 3986 unreserved `A-Za-z0-9-_.~` left as-is) and join with `&`.
pub fn encode_query(params: &[(&str, &str)]) -> String {
    fn push_enc(out: &mut String, s: &str) {
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else {
                use std::fmt::Write;
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    let mut out = String::new();
    for (i, (k, v)) in params.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        push_enc(&mut out, k);
        out.push('=');
        push_enc(&mut out, v);
    }
    out
}

/// Synchronous HTTPS GET request against `host` (`path_and_query` should start with `/`).
pub fn get_https(host: &str, path_and_query: &str, user_agent: &str, timeout_ms: i32) -> Result<Response, HttpError> {
    let ua_w = wide_null(user_agent);
    let host_w = wide_null(host);
    let path_w = wide_null(path_and_query);

    let session = unsafe { WinHttpOpen(PCWSTR(ua_w.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0) };
    if session.is_null() {
        return Err(last_error("WinHttpOpen"));
    }
    let session = Handle(session);

    unsafe { WinHttpSetTimeouts(session.0, timeout_ms, timeout_ms, timeout_ms, timeout_ms) }.map_err(|e| HttpError::Network(e.to_string()))?;

    let conn = unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0) };
    if conn.is_null() {
        return Err(last_error("WinHttpConnect"));
    }
    let conn = Handle(conn);

    let req = unsafe {
        WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req.is_null() {
        return Err(last_error("WinHttpOpenRequest"));
    }
    let req = Handle(req);

    unsafe { WinHttpSendRequest(req.0, None, None, 0, 0, 0) }.map_err(|_| last_error("WinHttpSendRequest"))?;
    unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) }.map_err(|_| last_error("WinHttpReceiveResponse"))?;

    let mut status: u32 = 0;
    let mut len: u32 = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
    }
    .map_err(|e| HttpError::Network(e.to_string()))?;

    let mut body = Vec::new();
    loop {
        let mut avail: u32 = 0;
        unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) }.map_err(|_| last_error("WinHttpQueryDataAvailable"))?;
        if avail == 0 {
            break;
        }
        let room = MAX_BODY.saturating_sub(body.len());
        if room == 0 {
            break;
        }
        let chunk = (avail as usize).min(room);
        let start = body.len();
        body.resize(start + chunk, 0);
        let mut read: u32 = 0;
        unsafe { WinHttpReadData(req.0, body[start..].as_mut_ptr().cast(), chunk as u32, &mut read) }.map_err(|_| last_error("WinHttpReadData"))?;
        body.truncate(start + read as usize);
        if read == 0 {
            break;
        }
    }

    Ok(Response { status: status as u16, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_query_params_utf8_and_punctuation() {
        assert_eq!(encode_query(&[("track_name", "Netes & Lirik?"), ("artist_name", "Hindia")]), "track_name=Netes%20%26%20Lirik%3F&artist_name=Hindia");
        assert_eq!(encode_query(&[("q", "夜に駆ける / YOASOBI ~v1.0_test-")]), "q=%E5%A4%9C%E3%81%AB%E9%A7%86%E3%81%91%E3%82%8B%20%2F%20YOASOBI%20~v1.0_test-");
    }
}
