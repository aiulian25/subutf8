use std::env;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::Value;
use subutf8_core::constants::UTF8_BYTE_ORDER_MARK;
use subutf8_core::input_scan::AllowedArea;
use tokio::sync::watch;
use tower::ServiceExt;

use crate::access::allowed_hosts;
use crate::constants::{
    API_PREFIX, CONTAINER_ADDRESS, CONTAINER_PORT, DEFAULT_WATCH_INTERVAL, INTERFACE_LANGUAGE,
    INTERFACE_LANGUAGE_OPTION, LOCALE_VARIABLE, PATH_VARIABLE, QUIET_OPTION, STATE_ROUTE,
    SUCCESS_EXIT_CODE, TOKEN_HEADER, UTF8_LOCALE, WARNINGS_EXIT_CODE,
};
use crate::server::{AppState, router};
use crate::settings::{Mode, Settings};
use crate::update::Package;
use crate::videos::MkvToolNix;

pub const TOKEN: &str = "0123456789abcdef0123456789abcdef";
pub const LOCAL_HOST: &str = "127.0.0.1:61880";
/// Hidden, so folder scans and the Browse view leave it out.
pub const TEST_DATA_FOLDER: &str = ".subutf8-data";
/// An ASS track, which SubUTF8 turns into SubRip (VIDEO-07): "Hello" from 1 to 2 seconds.
pub const ASS_SUBTITLES: &str = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\n\
    Format: Name, Fontname, Fontsize\nStyle: Default,Arial,20\n\n[Events]\n\
    Format: Layer, Start, End, Style, Text\nDialogue: 0,0:00:01.00,0:00:02.00,Default,Hello\n";
/// A USF track, a text format SubUTF8 does not convert (VIDEO-03).
pub const USF_SUBTITLES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
    <USFSubtitles version=\"1.0\"><metadata><title>Signs</title></metadata><subtitles>\
    <subtitle start=\"00:00:01.000\" stop=\"00:00:02.000\"><text>Hello</text></subtitle>\
    </subtitles></USFSubtitles>\n";
const MUX_OUTPUT_OPTION: &str = "-o";
const JSON_CONTENT_TYPE: &str = "application/json";
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../subutf8-core/tests/fixtures"
);
const WAIT_STEP: Duration = Duration::from_millis(20);
const WAIT_ATTEMPTS: usize = 500;

/// MKVToolNix as the build image installs it.
pub fn installed_tools() -> MkvToolNix {
    MkvToolNix::find(None, env::var_os(PATH_VARIABLE).as_deref())
        .expect("MKVToolNix is installed where the tests run")
}

/// Muxes a video from each input after its own options, separated by spaces, as a person would
/// with `mkvmerge`.
pub fn mux_video(video: &Path, inputs: &[(&str, &Path)]) {
    let mut command = Command::new(installed_tools().mkvmerge);
    command
        .env_clear()
        .env(LOCALE_VARIABLE, UTF8_LOCALE)
        .args([
            INTERFACE_LANGUAGE_OPTION,
            INTERFACE_LANGUAGE,
            QUIET_OPTION,
            MUX_OUTPUT_OPTION,
        ])
        .arg(video);
    for (options, input) in inputs {
        command.args(options.split_whitespace()).arg(input);
    }
    let status = command.status().unwrap();
    let is_muxed = matches!(status.code(), Some(SUCCESS_EXIT_CODE | WARNINGS_EXIT_CODE));
    assert!(is_muxed, "{status}");
}

/// A Matroska fixture, muxed by `generate-fixtures.sh`, such as `video-tracks.mkv`.
pub fn fixture_video(file_name: &str) -> PathBuf {
    Path::new(FIXTURES).join("source").join(file_name)
}

pub fn fixture_source(name: &str) -> PathBuf {
    Path::new(FIXTURES)
        .join("source")
        .join(format!("{name}.srt"))
}

/// ENC-14: what the fixture's converted output holds.
pub fn fixture_output(name: &str) -> String {
    let text = fs::read_to_string(
        Path::new(FIXTURES)
            .join("expected")
            .join(format!("{name}.txt")),
    )
    .unwrap();
    [UTF8_BYTE_ORDER_MARK, &text].concat()
}

/// The fixture names of the parity set, from `golden.sha256`.
pub fn parity_set() -> Vec<String> {
    fs::read_to_string(Path::new(FIXTURES).join("golden.sha256"))
        .unwrap()
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .map(|name| name.trim_end_matches(".srt").to_owned())
        .collect()
}

pub fn route(path: &str) -> String {
    format!("{API_PREFIX}{path}")
}

/// A Docker app whose mounted folders are `root` and `output`, writing dropped files to
/// `output`. It needs no token, and keeps its settings in `output`'s hidden data folder.
pub fn test_app(root: &Path, output: &Path) -> Router {
    router(test_state(root, output))
}

/// An app that, like the desktop one, requires `TOKEN`.
pub fn test_app_with_token(root: &Path) -> Router {
    router(state_with(Some(String::from(TOKEN)), root, root))
}

pub fn test_state(root: &Path, output: &Path) -> AppState {
    state_with(None, root, output)
}

fn state_with(token: Option<String>, root: &Path, output: &Path) -> AppState {
    let settings = Settings {
        mode: Mode::Container,
        token,
        allowed_hosts: allowed_hosts(&[]),
        listen_address: SocketAddr::from((Ipv4Addr::from(CONTAINER_ADDRESS), CONTAINER_PORT)),
        allowed_area: AllowedArea::new([root.to_path_buf(), output.to_path_buf()]),
        browse_start: root.to_path_buf(),
        default_output_folder: fs::canonicalize(output).unwrap(),
        has_output_mount: false,
        data_folder: output.join(TEST_DATA_FOLDER),
        watch_interval: DEFAULT_WATCH_INTERVAL,
        update_check_allowed: false,
        files_to_open: Vec::new(),
        video_tools: MkvToolNix::find(None, env::var_os(PATH_VARIABLE).as_deref()),
    };
    let (shutdown, _) = watch::channel(false);
    AppState::new(settings, None, Arc::new(shutdown), Package::Docker)
}

pub async fn send(app: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, headers, body.to_vec())
}

pub fn api_request(method: Method, uri: &str, body: Body) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, LOCAL_HOST)
        .header(TOKEN_HEADER, TOKEN)
        .header(header::CONTENT_TYPE, JSON_CONTENT_TYPE)
        .body(body)
        .unwrap()
}

pub async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    json: Option<Value>,
) -> (StatusCode, Value) {
    let body = json.map_or_else(Body::empty, |json| Body::from(json.to_string()));
    let (status, _, body) = send(app, api_request(method, uri, body)).await;
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, value)
}

pub async fn wait_for_conversion(app: &Router) -> Value {
    for _ in 0..WAIT_ATTEMPTS {
        let (_, state) = call(app, Method::GET, &route(STATE_ROUTE), None).await;
        if state["conversion"].is_null() {
            return state;
        }
        tokio::time::sleep(WAIT_STEP).await;
    }
    panic!("the conversion did not finish");
}
