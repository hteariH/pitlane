//! Dev-only mock Kunos lobby + mock AC HTTP/UDP servers for exercising the Online
//! browser end-to-end against `fake_ac` without needing live Kunos infrastructure.
//!
//! Run: `cargo run --manifest-path src-tauri/Cargo.toml --features dev-tools --example fake_online`
//! Then set Pitlane Settings -> Custom lobby URL to `http://127.0.0.1:18080`
//! (or Add server `127.0.0.1:18081` / `127.0.0.1:18082`).

use std::io::{Read, Write};
use std::net::{TcpListener, UdpSocket};
use std::thread;

fn serve_udp_ping(udp_port: u16, http_port: u16) {
    let sock = UdpSocket::bind(("127.0.0.1", udp_port)).expect("bind udp");
    let reply = [
        200_u8,
        http_port.to_le_bytes()[0],
        http_port.to_le_bytes()[1],
    ];
    let mut buf = [0_u8; 16];
    loop {
        if let Ok((n, from)) = sock.recv_from(&mut buf)
            && n == 4
            && buf[..4] == 200_i32.to_le_bytes()
        {
            let _ = sock.send_to(&reply, from);
        }
    }
}

fn serve_http(port: u16, handler: impl Fn(&str) -> (&'static str, String) + Send + 'static) {
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind tcp");
    for stream in listener.incoming().flatten() {
        let mut sock = stream;
        let mut buf = [0_u8; 2048];
        let n = sock.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .unwrap_or("/");
        let (status, body) = handler(path);
        let raw = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = sock.write_all(raw.as_bytes());
    }
}

fn main() {
    let s1_lobby = r#"{"ip":"127.0.0.1","cport":18081,"port":19601,"tport":19601,"name":"Pitlane Spa MX-5 Cup \u213918081","track":"spa","cars":["ks_mazda_mx5_cup","ks_porsche_911_gt3_r"],"clients":4,"maxclients":18,"pass":false,"country":["Germany","DE"],"session":1,"sessiontypes":[1,2,3],"durations":[900,600,8],"timeleft":420,"pickup":true,"timed":false}"#.to_string();
    let s1_info = r#"{"ip":"127.0.0.1","cport":18081,"port":19601,"tport":19601,"name":"Pitlane Spa MX-5 Cup \u213918081","track":"spa","cars":["ks_mazda_mx5_cup","ks_porsche_911_gt3_r"],"clients":4,"maxclients":18,"pass":false,"country":["Germany","DE"],"session":0,"sessiontypes":[1,2,3],"durations":[15,10,8],"timeleft":420,"pickup":true,"timed":false}"#.to_string();
    let s1_json = r#"{"Cars":[{"Model":"ks_mazda_mx5_cup","Skin":"01_red","DriverName":"Elena","DriverTeam":"Apex","IsConnected":true},{"Model":"ks_mazda_mx5_cup","Skin":"02_blue","IsConnected":false},{"Model":"ks_porsche_911_gt3_r","Skin":"01_factory","IsConnected":false}]}"#.to_string();
    let s1_details = r#"{"description":"Clean public track day at Spa. Respect blue flags.","ambientTemperature":22,"roadTemperature":31,"currentWeatherId":"3_clear","grip":98.5}"#.to_string();

    let s2_lobby = r#"{"ip":"127.0.0.1","cport":18082,"port":19602,"tport":19602,"name":"Nordschleife Mod GT3 [Password] \u213918082","track":"ks_nordschleife-endurance","cars":["ks_porsche_911_gt3_r","mod_gt3_2026"],"clients":12,"maxclients":24,"pass":true,"country":["Italy","IT"],"session":2,"sessiontypes":[1,2,3],"durations":[1200,900,1800],"timeleft":610,"pickup":true,"timed":true}"#.to_string();
    let s2_info = r#"{"ip":"127.0.0.1","cport":18082,"port":19602,"tport":19602,"name":"Nordschleife Mod GT3 [Password] \u213918082","track":"ks_nordschleife-endurance","cars":["ks_porsche_911_gt3_r","mod_gt3_2026"],"clients":12,"maxclients":24,"pass":true,"country":["Italy","IT"],"session":1,"sessiontypes":[1,2,3],"durations":[20,15,30],"timeleft":610,"pickup":true,"timed":true}"#.to_string();
    let s2_json = r#"{"Cars":[{"Model":"ks_porsche_911_gt3_r","Skin":"01_factory","DriverName":"Marco","DriverTeam":"Scuderia","IsConnected":true},{"Model":"mod_gt3_2026","Skin":"default","IsConnected":false}]}"#.to_string();
    let s2_details = r#"{"description":"Endurance league practice with CSP lighting.","ambientTemperature":18,"roadTemperature":24,"currentWeatherId":"4_mid_clear","grip":97.0,"csp":{"requiredVersion":2144},"content":{"cars":{"mod_gt3_2026":{"url":"https://example.com/mods/mod_gt3_2026.zip","version":"1.2"}}}}"#.to_string();

    let lobby_json = format!("[{s1_lobby},{s2_lobby}]");

    thread::spawn(|| serve_udp_ping(19601, 18081));
    thread::spawn(|| serve_udp_ping(19602, 18082));
    thread::spawn(move || {
        serve_http(18081, move |path| {
            if path.starts_with("/INFO") {
                ("200 OK", s1_info.clone())
            } else if path.starts_with("/JSON") {
                ("200 OK", s1_json.clone())
            } else if path.starts_with("/api/details") {
                ("200 OK", s1_details.clone())
            } else {
                ("404 Not Found", "{}".into())
            }
        });
    });
    thread::spawn(move || {
        serve_http(18082, move |path| {
            if path.starts_with("/INFO") {
                ("200 OK", s2_info.clone())
            } else if path.starts_with("/JSON") {
                ("200 OK", s2_json.clone())
            } else if path.starts_with("/api/details") {
                ("200 OK", s2_details.clone())
            } else {
                ("404 Not Found", "{}".into())
            }
        });
    });

    println!("Mock Kunos lobby running on http://127.0.0.1:18080");
    println!("Mock AC servers: 127.0.0.1:18081 (UDP 19601), 127.0.0.1:18082 (UDP 19602)");
    println!("Press Ctrl+C to stop.");
    serve_http(18080, move |path| {
        if path.starts_with("/lobby.ashx/list") || path == "/servers.json" {
            ("200 OK", lobby_json.clone())
        } else {
            ("404 Not Found", "[]".into())
        }
    });
}
