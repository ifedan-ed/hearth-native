//! The bulk client against a TLS server that offers HTTP/2 and HTTP/1.1
//! by ALPN, as Caddy does: files' bytes (a chunk's PUT, a download, a
//! range) go over HTTP/1.1, calls stay on HTTP/2.
//!
//! With HN_TRANSFER_MEASURE=1 one more test measures the transports
//! through a proxy that delays every byte by half a round trip (Hearth
//! far away), the server's HTTP/2 receive window at hyper's default (1 MiB,
//! as Go's behind Caddy): four 10 MiB chunks up at once, four 10 MiB
//! ranges down at once and one 40 MiB stream down, in MB/s, for HTTP/1.1,
//! HTTP/2 with reqwest's default windows (the core before) and HTTP/2 with
//! 16/32 MiB windows. Printed, and written to .work/out/transfer-measure.txt
//! of the checkout (testrun brings .work/out back). The proxy buffers
//! without limit, so TCP's own windows never bind: what it shows is the
//! HTTP/2 flow-control windows, not a real line's congestion control.
//!
//!   HN_TRANSFER_MEASURE=1 x86run native <worktree> core quick

use super::*;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use std::net::SocketAddr;
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn app() -> AppId {
    AppId { platform: "android".into(), build: 1 }
}

/// The bytes the test server sends for every download: 40 MiB that do
/// not repeat in a short period.
const FILE: usize = 40 << 20;

fn file_bytes() -> Bytes {
    Bytes::from((0..FILE).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect::<Vec<u8>>())
}

/// What the server saw: each request's method, path and HTTP version.
type Seen = Arc<Mutex<Vec<(String, String, hyper::Version)>>>;

/// A TLS server on 127.0.0.1 with a certificate of a CA made here, both
/// protocols offered (h2 first, as Caddy). Answers: PUT reads the body
/// and says 204; GET of /api/v1/files/content the file (206 to a Range);
/// anything else 200 `{}`. Returns its address and the CA's PEM.
async fn tls_server(seen: Seen) -> (SocketAddr, Vec<u8>) {
    use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyPair};
    use tokio_rustls::rustls;
    let ca_key = KeyPair::generate().unwrap();
    let mut ca = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca = ca.self_signed(&ca_key).unwrap();
    let key = KeyPair::generate().unwrap();
    let leaf = CertificateParams::new(vec!["127.0.0.1".to_string()]).unwrap().signed_by(&key, &ca, &ca_key).unwrap();
    let mut tls = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![leaf.der().clone()], rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()))
        .unwrap();
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(tls));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let file = file_bytes();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, seen, file) = (acceptor.clone(), seen.clone(), file.clone());
            tokio::spawn(async move {
                let Ok(stream) = acceptor.accept(tcp).await else { return };
                let service = hyper::service::service_fn(move |r| answer(r, seen.clone(), file.clone()));
                // hyper's HTTP/2 server windows stay at their defaults
                // (1 MiB), as Go's behind Caddy.
                let _ = hyper_util::server::conn::auto::Builder::new(hyper_util::rt::TokioExecutor::new())
                    .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                    .await;
            });
        }
    });
    (addr, ca.pem().into_bytes())
}

async fn answer(
    r: hyper::Request<Incoming>,
    seen: Seen,
    file: Bytes,
) -> Result<hyper::Response<Full<Bytes>>, std::convert::Infallible> {
    let (method, path) = (r.method().to_string(), r.uri().path().to_string());
    seen.lock().unwrap().push((method.clone(), path.clone(), r.version()));
    let range = r.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
    let res = hyper::Response::builder();
    Ok(match (method.as_str(), path.as_str()) {
        ("PUT", _) => {
            // Read the whole body, as Hearth writes a chunk down.
            let _ = r.into_body().collect().await;
            res.status(204).body(Full::default()).unwrap()
        }
        ("GET", "/api/v1/files/content") => match range.and_then(|v| parse_range(&v)) {
            Some((from, to)) => res
                .status(206)
                .header("content-range", format!("bytes {from}-{to}/{}", file.len()))
                .header("etag", "\"e1\"")
                .body(Full::new(file.slice(from..=to)))
                .unwrap(),
            None => res.status(200).header("etag", "\"e1\"").body(Full::new(file)).unwrap(),
        },
        _ => res.status(200).header("content-type", "application/json").body(Full::new(Bytes::from("{}"))).unwrap(),
    })
}

/// `bytes=FROM-TO` (both given, as the core asks).
fn parse_range(v: &str) -> Option<(usize, usize)> {
    let (a, b) = v.strip_prefix("bytes=")?.split_once('-')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn temp_file(name: &str, len: usize) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("hearth-bulk-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join(name);
    std::fs::write(&f, vec![7u8; len]).unwrap();
    f
}

#[tokio::test]
async fn files_bytes_go_over_http1_and_calls_stay_on_http2() {
    let seen: Seen = Default::default();
    let (addr, ca) = tls_server(seen.clone()).await;
    let c = Client::for_measurement(&format!("https://{addr}"), &app(), BULK_TRANSPORT, Some(&ca)).unwrap();
    c.set_token(Some("t".into()));

    // A call: on the main client.
    let _ = c.me().await;
    // A chunk of an upload, a whole download and one range: on the bulk client.
    let chunk = temp_file("chunk.bin", 3 << 20);
    let put = c.send_file(&c.uploads_chunk_request("u1", 1, None), &chunk, 0, 3 << 20).await.unwrap();
    assert_eq!(put.status, 204);
    let whole = chunk.with_file_name("whole.bin");
    let get =
        c.fetch_to(&c.files_download_request(Some("/a.bin"), None, None, None, None, None), &whole).await.unwrap();
    assert_eq!((get.status, std::fs::metadata(&whole).unwrap().len()), (200, FILE as u64));
    let part = chunk.with_file_name("part.bin");
    std::fs::write(&part, vec![0u8; FILE]).unwrap();
    let got = AtomicU64::new(0);
    let req = c.files_download_request(Some("/a.bin"), None, None, None, None, None);
    let (ranged, written) = c.fetch_range_to(&req, &part, 1 << 20, 1 << 20, &got).await.unwrap();
    assert_eq!((ranged.status, written), (206, true));
    let _ = std::fs::remove_dir_all(chunk.parent().unwrap());

    let seen = seen.lock().unwrap().clone();
    let version = |m: &str, p: &str| {
        seen.iter().filter(|(sm, sp, _)| sm == m && sp.ends_with(p)).map(|(_, _, v)| *v).collect::<Vec<_>>()
    };
    assert_eq!(version("GET", "/auth/me"), vec![hyper::Version::HTTP_2], "calls stay on HTTP/2: {seen:?}");
    assert_eq!(version("PUT", "/uploads/u1/1"), vec![hyper::Version::HTTP_11], "a chunk goes over HTTP/1.1: {seen:?}");
    assert_eq!(
        version("GET", "/files/content"),
        vec![hyper::Version::HTTP_11, hyper::Version::HTTP_11],
        "a download and a range go over HTTP/1.1: {seen:?}"
    );
}

#[test]
fn the_apps_send_files_bytes_over_http1() {
    // The one setting, as chosen (docs/decisions.md, "Files' bytes over
    // HTTP/1.1"): a change of it is a measured decision, never a quiet edit.
    assert_eq!(BULK_TRANSPORT, BulkTransport::Http1);
}

/// A proxy on 127.0.0.1 to `upstream` that holds every byte `one_way`
/// before passing it on, each way: a round trip of twice that. It reads
/// without limit, so only the protocols' own windows hold a transfer back.
async fn delay_proxy(upstream: SocketAddr, one_way: Duration) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let Ok(server) = TcpStream::connect(upstream).await else { continue };
            let _ = (client.set_nodelay(true), server.set_nodelay(true));
            let (cr, cw) = client.into_split();
            let (sr, sw) = server.into_split();
            tokio::spawn(delayed(cr, sw, one_way));
            tokio::spawn(delayed(sr, cw, one_way));
        }
    });
    addr
}

/// One direction of [`delay_proxy`]: what is read now is written `by` later.
async fn delayed(mut from: tokio::net::tcp::OwnedReadHalf, mut to: tokio::net::tcp::OwnedWriteHalf, by: Duration) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    tokio::spawn(async move {
        while let Some((due, bytes)) = rx.recv().await {
            tokio::time::sleep_until(due).await;
            if to.write_all(&bytes).await.is_err() {
                return;
            }
        }
        let _ = to.shutdown().await;
    });
    let mut buf = vec![0u8; 256 << 10];
    while let Ok(n) = from.read(&mut buf).await {
        if n == 0 || tx.send((tokio::time::Instant::now() + by, buf[..n].to_vec())).is_err() {
            return;
        }
    }
}

/// MB/s of `bytes` in `since`.
fn mbps(bytes: usize, since: std::time::Instant) -> f64 {
    bytes as f64 / 1e6 / since.elapsed().as_secs_f64()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn measure_the_bulk_transports_far_away() {
    if std::env::var("HN_TRANSFER_MEASURE").as_deref() != Ok("1") {
        return;
    }
    let (server, ca) = tls_server(Default::default()).await;
    let mut report = String::new();
    for rtt_ms in [20u64, 150] {
        let proxy = delay_proxy(server, Duration::from_millis(rtt_ms / 2)).await;
        let transports = [
            ("http/1.1", BulkTransport::Http1),
            // reqwest's (hyper's) defaults: the core before.
            ("h2 2/5 MiB windows", BulkTransport::Http2 { stream_window: 2 << 20, connection_window: 5 << 20 }),
            ("h2 16/32 MiB windows", BulkTransport::Http2 { stream_window: 16 << 20, connection_window: 32 << 20 }),
        ];
        for (name, bulk) in transports {
            let c = Client::for_measurement(&format!("https://{proxy}"), &app(), bulk, Some(&ca)).unwrap();
            let chunk = 10 << 20;
            let src = temp_file("up.bin", chunk);
            // Warm: the connections made (TLS, the protocol) before timing.
            let _ = c.send_file(&c.uploads_chunk_request("w", 1, None), &src, 0, 1).await.unwrap();
            // Four chunks up at once (the core's CHUNKS_AT_ONCE).
            let t = std::time::Instant::now();
            let ups = (1..=4).map(|n| {
                let (c, src) = (c.clone(), src.clone());
                tokio::spawn(
                    async move { c.send_file(&c.uploads_chunk_request("m", n, None), &src, 0, chunk as u64).await },
                )
            });
            for u in ups.collect::<Vec<_>>() {
                assert_eq!(u.await.unwrap().unwrap().status, 204);
            }
            let up = mbps(4 * chunk, t);
            // Four ranges down at once (the core's RANGES_AT_ONCE).
            let part = src.with_file_name("down.bin");
            std::fs::write(&part, vec![0u8; FILE]).unwrap();
            let t = std::time::Instant::now();
            let downs = (0..4).map(|i| {
                let (c, part) = (c.clone(), part.clone());
                tokio::spawn(async move {
                    let req = c.files_download_request(Some("/m.bin"), None, None, None, None, None);
                    let len = (FILE / 4) as u64;
                    c.fetch_range_to(&req, &part, i * len, len, &AtomicU64::new(0)).await
                })
            });
            for d in downs.collect::<Vec<_>>() {
                assert!(d.await.unwrap().unwrap().1);
            }
            let ranges = mbps(FILE, t);
            // One stream down.
            let t = std::time::Instant::now();
            let one = c
                .fetch_to(&c.files_download_request(Some("/m.bin"), None, None, None, None, None), &part)
                .await
                .unwrap();
            assert_eq!(one.status, 200);
            let stream = mbps(FILE, t);
            let _ = std::fs::remove_dir_all(src.parent().unwrap());
            let line = format!("rtt {rtt_ms} ms, {name}: 4 chunks up {up:.1} MB/s, 4 ranges down {ranges:.1} MB/s, ");
            let line = format!("{line}one stream down {stream:.1} MB/s\n");
            print!("{line}");
            report.push_str(&line);
        }
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.work/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("transfer-measure.txt"), report).unwrap();
}
