//! Opt-in LAN lyrics stand. The token stays in the URL fragment, never an HTTP query.
use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{sse::Event, Html, IntoResponse, Response, Sse},
    routing::{get, post},
    Json, Router,
};
use futures_util::stream;
use qrcode::{render::svg, QrCode};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::{
    convert::Infallible,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    sync::{watch, OwnedSemaphorePermit, Semaphore},
};

const TTL: Duration = Duration::from_secs(2 * 60 * 60);
const MAX_CLIENTS: usize = 4;
const MAX_CONNECTIONS: usize = 16;

#[derive(Clone, Default, Debug, Deserialize, Serialize)]
pub struct Line {
    pub at_ms: Option<u64>,
    pub text: String,
}

#[derive(Clone, Default, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Snapshot {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub phrase_loop: Option<[u64; 2]>,
    pub energy: f32,
    pub lyrics: Vec<Line>,
    pub xy: [f32; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Control {
    Play,
    Pause,
    Next,
    Prev,
    Seek { position_ms: u64 },
    Xy { x: f32, y: f32 },
}

#[derive(Clone, Default, Debug, Serialize)]
pub struct Status {
    pub running: bool,
    pub pairing_url: Option<String>,
    pub qr_svg: Option<String>,
    pub expires_in_seconds: u64,
    pub clients: usize,
}

type Handler = Arc<dyn Fn(Control) -> Result<(), String> + Send + Sync>;

pub struct Companion {
    running: Mutex<Option<Arc<Session>>>,
    snapshot: watch::Sender<Snapshot>,
    control: Handler,
}

struct Session {
    host: String,
    token: String,
    url: String,
    qr: String,
    expires: Instant,
    stop: watch::Sender<bool>,
    snapshot: watch::Sender<Snapshot>,
    clients: Arc<Semaphore>,
    control: Handler,
    rate: Mutex<(Instant, u16)>,
}

impl Companion {
    pub fn new(control: Handler) -> Self {
        Self {
            running: Mutex::new(None),
            snapshot: watch::channel(Snapshot::default()).0,
            control,
        }
    }

    pub async fn start(&self) -> Result<Status, String> {
        self.start_on(lan_address()?)
    }

    fn start_on(&self, ip: IpAddr) -> Result<Status, String> {
        let mut running = self.running.lock().map_err(|e| e.to_string())?;
        if let Some(session) = running.as_ref().filter(|s| s.live()) {
            return Ok(session.status());
        }
        if let Some(previous) = running.take() {
            previous.stop.send_replace(true);
        }
        let listener = std::net::TcpListener::bind((ip, 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let host = listener.local_addr().map_err(|e| e.to_string())?.to_string();
        let listener = TcpListener::from_std(listener).map_err(|e| e.to_string())?;
        let mut bytes = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut bytes);
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let url = format!("http://{host}/#{token}");
        let qr = QrCode::new(url.as_bytes()).map_err(|e| e.to_string())?
            .render::<svg::Color>().min_dimensions(240, 240).build();
        let session = Arc::new(Session {
            host, token, url, qr, expires: Instant::now() + TTL,
            stop: watch::channel(false).0, snapshot: self.snapshot.clone(),
            clients: Arc::new(Semaphore::new(MAX_CLIENTS)),
            control: self.control.clone(), rate: Mutex::new((Instant::now(), 0)),
        });
        let router = Router::new()
            .route("/", get(index))
            .route("/stage.js", get(script))
            .route("/events", get(events))
            .route("/control", post(control))
            .fallback(|| async { StatusCode::NOT_FOUND })
            .layer(DefaultBodyLimit::max(1024))
            .layer(middleware::from_fn_with_state(session.clone(), guard))
            .with_state(session.clone());
        let server_session = session.clone();
        let mut stopped = session.stop.subscribe();
        tokio::spawn(async move {
            let shutdown = async move {
                tokio::select! {
                    _ = tokio::time::sleep_until(server_session.expires.into()) => {},
                    _ = stopped.changed() => {},
                }
                server_session.stop.send_replace(true);
            };
            let listener = LimitedListener { listener, slots: Arc::new(Semaphore::new(MAX_CONNECTIONS)) };
            let _ = axum::serve(listener, router).with_graceful_shutdown(shutdown).await;
        });
        let status = session.status();
        *running = Some(session);
        Ok(status)
    }

    pub fn stop(&self) -> Status {
        if let Ok(mut running) = self.running.lock() {
            if let Some(session) = running.take() {
                session.stop.send_replace(true);
            }
        }
        Status::default()
    }

    pub fn status(&self) -> Status {
        self.running.lock().ok().and_then(|s| s.as_ref().map(|s| s.status())).unwrap_or_default()
    }

    pub fn publish(&self, mut state: Snapshot) {
        state.title = state.title.chars().take(240).collect();
        state.artist = state.artist.chars().take(240).collect();
        state.duration_ms = state.duration_ms.min(24 * 60 * 60 * 1000);
        state.position_ms = state.position_ms.min(state.duration_ms);
        state.phrase_loop = state.phrase_loop.filter(|[start,end]| *end <= state.duration_ms && end.saturating_sub(*start) >= 100);
        state.energy = if state.energy.is_finite() { state.energy.clamp(0.0, 1.0) } else { 0.0 };
        state.xy = state.xy.map(|x| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 });
        state.lyrics.truncate(500);
        for line in &mut state.lyrics {
            line.text = line.text.chars().take(256).collect();
        }
        self.snapshot.send_replace(state);
    }
}

impl Drop for Companion {
    fn drop(&mut self) { self.stop(); }
}

impl Session {
    fn live(&self) -> bool { Instant::now() < self.expires && !*self.stop.borrow() }
    fn status(&self) -> Status {
        if !self.live() { return Status::default(); }
        Status {
            running: true, pairing_url: Some(self.url.clone()), qr_svg: Some(self.qr.clone()),
            expires_in_seconds: self.expires.saturating_duration_since(Instant::now()).as_secs(),
            clients: MAX_CLIENTS - self.clients.available_permits(),
        }
    }
}

fn lan_address() -> Result<IpAddr, String> {
    // UDP connect only selects an interface; it does not send a packet.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
    socket.connect((Ipv4Addr::new(10, 255, 255, 255), 9)).map_err(|e| e.to_string())?;
    let ip = socket.local_addr().map_err(|e| e.to_string())?.ip();
    match ip {
        IpAddr::V4(v4) if v4.is_private() || v4.is_link_local() => Ok(ip),
        _ => Err("Connect this computer to a local Wi-Fi or Ethernet network first.".into()),
    }
}

fn authorized(headers: &HeaderMap, session: &Session) -> bool {
    let value = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("");
    let token = value.strip_prefix("Bearer ").unwrap_or("").as_bytes();
    token.len() == session.token.len()
        && token.iter().zip(session.token.as_bytes()).fold(0u8, |diff, (a,b)| diff | (a ^ b)) == 0
}

async fn guard(State(session): State<Arc<Session>>, request: Request, next: Next) -> Response {
    if !session.live() { return StatusCode::GONE.into_response(); }
    let headers = request.headers();
    if headers.get(header::HOST).and_then(|v| v.to_str().ok()) != Some(session.host.as_str()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let expected_origin = format!("http://{}", session.host);
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if origin.is_some_and(|o| o != expected_origin)
        || (request.method() == axum::http::Method::POST && origin != Some(expected_origin.as_str())) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !matches!(request.uri().path(), "/" | "/stage.js") && !authorized(headers, &session) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut response = match tokio::time::timeout(Duration::from_secs(5), next.run(request)).await {
        Ok(response) => response,
        Err(_) => StatusCode::REQUEST_TIMEOUT.into_response(),
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert("content-security-policy", HeaderValue::from_static("default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; img-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"));
    response
}

async fn index() -> Html<&'static str> { Html(include_str!("companion.html")) }
async fn script() -> impl IntoResponse { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], include_str!("companion.js")) }

async fn events(State(session): State<Arc<Session>>) -> Response {
    let Ok(permit) = session.clients.clone().try_acquire_owned() else { return StatusCode::TOO_MANY_REQUESTS.into_response(); };
    let updates = session.snapshot.subscribe();
    let stopped = session.stop.subscribe();
    let source = stream::unfold((updates, stopped, permit, true, false), |(mut updates, mut stopped, permit, first, ended)| async move {
        if ended { return None; }
        if !first {
            tokio::select! {
                changed = updates.changed() => { if changed.is_err() { return None; } },
                _ = stopped.changed() => {},
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        if *stopped.borrow() {
            return Some((Ok::<_, Infallible>(Event::default().data(r#"{"ended":true}"#)), (updates, stopped, permit, false, true)));
        }
        let json = serde_json::to_string(&*updates.borrow_and_update()).ok()?;
        Some((Ok::<_, Infallible>(Event::default().data(json)), (updates, stopped, permit, false, false)))
    });
    Sse::new(source).keep_alive(axum::response::sse::KeepAlive::new().interval(Duration::from_secs(10))).into_response()
}

async fn control(State(session): State<Arc<Session>>, Json(value): Json<serde_json::Value>) -> Response {
    // Serde's internally tagged unit variants otherwise ignore unexpected fields.
    if matches!(value.get("kind").and_then(|v| v.as_str()), Some("play" | "pause" | "next" | "prev"))
        && value.as_object().is_some_and(|object| object.len() != 1) {
        return StatusCode::UNPROCESSABLE_ENTITY.into_response();
    }
    let Ok(command) = serde_json::from_value::<Control>(value) else {
        return StatusCode::UNPROCESSABLE_ENTITY.into_response();
    };
    let mut rate = session.rate.lock().unwrap_or_else(|e| e.into_inner());
    if rate.0.elapsed() >= Duration::from_secs(1) { *rate = (Instant::now(), 0); }
    rate.1 = rate.1.saturating_add(1);
    if rate.1 > 40 { return StatusCode::TOO_MANY_REQUESTS.into_response(); }
    drop(rate);
    let valid = match command {
        Control::Seek { position_ms } => position_ms <= session.snapshot.borrow().duration_ms,
        Control::Xy { x, y } => x.is_finite() && y.is_finite() && (-1.0..=1.0).contains(&x) && (-1.0..=1.0).contains(&y),
        _ => true,
    };
    if !valid { return StatusCode::UNPROCESSABLE_ENTITY.into_response(); }
    match (session.control)(command) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => (StatusCode::CONFLICT, "The desktop player could not apply this control.").into_response(),
    }
}

// Bound accepted sockets as well as paired streams, including clients that never finish HTTP headers.
struct LimitedListener { listener: TcpListener, slots: Arc<Semaphore> }
struct LimitedIo { socket: TcpStream, _permit: OwnedSemaphorePermit }
impl axum::serve::Listener for LimitedListener {
    type Io = LimitedIo;
    type Addr = SocketAddr;
    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let permit = self.slots.clone().acquire_owned().await.expect("listener slots stay open");
            match self.listener.accept().await {
                Ok((socket, address)) => return (LimitedIo { socket, _permit: permit }, address),
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    }
    fn local_addr(&self) -> io::Result<SocketAddr> { self.listener.local_addr() }
}
impl AsyncRead for LimitedIo {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_read(cx, buf)
    }
}
impl AsyncWrite for LimitedIo {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> { Pin::new(&mut self.socket).poll_write(cx, bytes) }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> { Pin::new(&mut self.socket).poll_flush(cx) }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> { Pin::new(&mut self.socket).poll_shutdown(cx) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn setup() -> (Companion, Arc<Mutex<Vec<Control>>>) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let record = calls.clone();
        let companion = Companion::new(Arc::new(move |command| { record.lock().unwrap().push(command); Ok(()) }));
        companion.publish(Snapshot { title: "Test <script>".into(), duration_ms: 180_000, ..Default::default() });
        (companion, calls)
    }

    fn pair(status: &Status) -> (String, String) {
        let (url, token) = status.pairing_url.as_ref().unwrap().split_once('#').unwrap();
        (url.trim_start_matches("http://").trim_end_matches('/').into(), token.into())
    }

    async fn request(host: &str, method: &str, path: &str, headers: &str, body: &str) -> String {
        let mut socket = TcpStream::connect(host).await.unwrap();
        let raw = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}", body.len());
        socket.write_all(raw.as_bytes()).await.unwrap();
        let mut response = String::new();
        tokio::time::timeout(Duration::from_secs(3), socket.read_to_string(&mut response)).await.unwrap().unwrap();
        response
    }

    fn authenticated(host: &str, token: &str) -> String {
        format!("Authorization: Bearer {token}\r\nOrigin: http://{host}\r\nContent-Type: application/json\r\n")
    }

    #[tokio::test]
    async fn opt_in_http_auth_origin_body_and_control_boundaries() {
        let (companion, calls) = setup();
        assert!(!companion.status().running);
        let status = companion.start_on(Ipv4Addr::LOCALHOST.into()).unwrap();
        assert!(status.qr_svg.as_ref().unwrap().contains("<svg"));
        assert!(status.expires_in_seconds <= TTL.as_secs());
        let (host, token) = pair(&status);
        let auth = authenticated(&host, &token);
        let html = request(&host, "GET", "/", "", "").await;
        assert!(html.starts_with("HTTP/1.1 200"));
        assert!(html.contains("Pocket Stage"));
        assert!(!html.contains(&token));
        assert!(html.to_lowercase().contains("content-security-policy:"));
        assert!(request(&host, "GET", "/events", "", "").await.starts_with("HTTP/1.1 401"));
        assert!(request(&host, "GET", "/events", &format!("Authorization: Bearer {token}\r\nOrigin: https://evil.example\r\n"), "").await.starts_with("HTTP/1.1 403"));
        assert!(request(&host, "POST", "/control", &format!("Authorization: Bearer {token}\r\nContent-Type: application/json\r\n"), r#"{"kind":"next"}"#).await.starts_with("HTTP/1.1 403"));
        assert!(request(&host, "POST", "/control", &auth, r#"{"kind":"seek","position_ms":180001}"#).await.starts_with("HTTP/1.1 422"));
        assert!(request(&host, "POST", "/control", &auth, r#"{"kind":"xy","x":1.1,"y":0}"#).await.starts_with("HTTP/1.1 422"));
        assert!(request(&host, "POST", "/control", &auth, r#"{"kind":"next","path":"C:/private"}"#).await.starts_with("HTTP/1.1 422"));
        assert!(request(&host, "POST", "/control", &auth, &" ".repeat(2048)).await.starts_with("HTTP/1.1 413"));
        assert!(request(&host, "POST", "/control", &auth, r#"{"kind":"next"}"#).await.starts_with("HTTP/1.1 204"));
        assert!(matches!(calls.lock().unwrap().as_slice(), [Control::Next]));
        assert!(!companion.stop().running);
        assert!(!companion.status().running);
        let restarted = companion.start_on(Ipv4Addr::LOCALHOST.into()).unwrap();
        let (new_host, new_token) = pair(&restarted);
        assert_ne!(token, new_token);
        assert!(request(&new_host, "POST", "/control", &authenticated(&new_host, &token), r#"{"kind":"next"}"#).await.starts_with("HTTP/1.1 401"));
        companion.stop();
    }

    async fn stream_socket(host: &str, token: &str) -> (TcpStream, String) {
        let mut socket = TcpStream::connect(host).await.unwrap();
        socket.write_all(format!("GET /events HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n\r\n").as_bytes()).await.unwrap();
        let mut response = vec![0u8; 4096];
        let count = tokio::time::timeout(Duration::from_secs(3), socket.read(&mut response)).await.unwrap().unwrap();
        (socket, String::from_utf8_lossy(&response[..count]).into_owned())
    }

    #[tokio::test]
    async fn stream_limit_stop_closes_streams_and_controls_rate_limit() {
        let (companion, _) = setup();
        let (host, token) = pair(&companion.start_on(Ipv4Addr::LOCALHOST.into()).unwrap());
        let mut sockets = Vec::new();
        for _ in 0..MAX_CLIENTS {
            let (socket, response) = stream_socket(&host, &token).await;
            assert!(response.starts_with("HTTP/1.1 200"));
            assert!(response.contains("text/event-stream"));
            sockets.push(socket);
        }
        assert_eq!(companion.status().clients, MAX_CLIENTS);
        assert!(stream_socket(&host, &token).await.1.starts_with("HTTP/1.1 429"));
        let session = companion.running.lock().unwrap().as_ref().unwrap().clone();
        *session.rate.lock().unwrap() = (Instant::now(), 40);
        assert!(request(&host, "POST", "/control", &authenticated(&host, &token), r#"{"kind":"next"}"#).await.starts_with("HTTP/1.1 429"));
        companion.stop();
        assert!(!session.live());
        for mut socket in sockets {
            let mut rest = Vec::new();
            tokio::time::timeout(Duration::from_secs(3), socket.read_to_end(&mut rest)).await.unwrap().unwrap();
            assert!(String::from_utf8_lossy(&rest).contains(r#"{"ended":true}"#));
        }
    }

    #[tokio::test]
    async fn host_spoof_and_path_access_are_rejected() {
        let (companion, _) = setup();
        let (host, token) = pair(&companion.start_on(Ipv4Addr::LOCALHOST.into()).unwrap());
        let mut socket = TcpStream::connect(&host).await.unwrap();
        socket.write_all(b"GET / HTTP/1.1\r\nHost: attacker.example\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut response = String::new();
        tokio::time::timeout(Duration::from_secs(3), socket.read_to_string(&mut response)).await.unwrap().unwrap();
        assert!(response.starts_with("HTTP/1.1 403"));
        assert!(request(&host, "GET", "/../../Cargo.toml", &authenticated(&host, &token), "").await.starts_with("HTTP/1.1 404"));
        assert!(request(&host, "GET", "/control?command=next", &authenticated(&host, &token), "").await.starts_with("HTTP/1.1 405"));
        companion.stop();
    }

    #[test]
    fn snapshots_bound_payloads_and_reject_nonfinite_values() {
        let (companion, _) = setup();
        companion.publish(Snapshot {
            title: "歌".repeat(1000), energy: f32::NAN, xy: [f32::INFINITY, -20.0],
            position_ms: u64::MAX, duration_ms: u64::MAX,
            phrase_loop: Some([200,100]),
            lyrics: vec![Line { at_ms: None, text: "x".repeat(1000) }; 1000],
            ..Default::default()
        });
        let snapshot = companion.snapshot.borrow();
        assert_eq!(snapshot.title.chars().count(), 240);
        assert_eq!(snapshot.lyrics.len(), 500);
        assert_eq!(snapshot.lyrics[0].text.len(), 256);
        assert_eq!(snapshot.energy, 0.0);
        assert_eq!(snapshot.xy, [0.0, -1.0]);
        assert_eq!(snapshot.position_ms, 86_400_000);
        assert!(snapshot.phrase_loop.is_none());
        assert!(serde_json::to_string(&*snapshot).is_ok());
    }
}
