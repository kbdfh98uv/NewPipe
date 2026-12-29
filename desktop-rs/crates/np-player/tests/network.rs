#![cfg(feature = "mpv")]
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::Duration,
};
#[test]
#[ignore = "Requires libmpv API 2 and NP_TEST_HEADLESS=1"]
fn reconnect_local() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/test.wav", l.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        for i in 0..4 {
            let (mut s, _) = l.accept().unwrap();
            let mut b = [0; 4096];
            let _ = s.read(&mut b);
            if i == 0 {
                let _ = write!(
                    s,
                    "HTTP/1.1 500 Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                continue;
            }
            if i == 2 {
                std::thread::sleep(Duration::from_secs(11));
                continue;
            }
            if i == 1 {
                continue;
            }
            let mut wav=b"RIFF\x64\x06\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x40\x06\0\0".to_vec();
            wav.resize(1644, 0);
            write!(s,"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",wav.len()).unwrap();
            s.write_all(&wav).unwrap();
        }
    });
    let s = np_core::Settings {
        audio_only: true,
        ..Default::default()
    };
    let p = np_player::Player::open(
        &s,
        &[np_core::Track {
            url: url.into(),
            mime: "audio/wav".into(),
            height: 0,
            fps: 0,
            bitrate: 0,
            label: String::new(),
            role: Default::default(),
        }],
        None,
    )
    .unwrap();
    p.wait().unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert!(worker.is_finished());
    worker.join().unwrap();
}

#[test]
#[ignore = "Requires libmpv API 2 and NP_TEST_HEADLESS=1"]
fn position_appears_once_loaded() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/long.wav", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { return };
            let mut b = [0; 4096];
            let _ = s.read(&mut b);
            // Ten seconds of silence, 8 kHz mono 16 bit.
            let mut wav = b"RIFF\x24\x71\x02\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\x71\x02\0".to_vec();
            wav.resize(44 + 160_000, 0);
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                wav.len()
            );
            let _ = s.write_all(&wav);
        }
    });
    let s = np_core::Settings {
        audio_only: true,
        ..Default::default()
    };
    let track = np_core::Track {
        url: url.into(),
        mime: "audio/wav".into(),
        height: 0,
        fps: 0,
        bitrate: 0,
        label: String::new(),
        role: Default::default(),
    };
    let mut p = np_player::Player::open(&s, &[track], None).unwrap();
    let loaded = (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        p.position().is_some()
    });
    assert!(
        loaded,
        "mpv never reported a position for the requested file"
    );
    // Removing the spare module reference must never invalidate an active handle.
    #[cfg(target_os = "linux")]
    np_player::Player::release_idle_module();

    let (tx, rx) = std::sync::mpsc::channel();
    p.wake(move || {
        let _ = tx.send(());
    })
    .unwrap();
    for (property, value) in [
        ("pause", "yes"),
        ("mute", "yes"),
        ("mute", "no"),
        ("pause", "no"),
    ] {
        p.event(0.).unwrap();
        p.take_controls_changed();
        p.take_sound_changed();
        p.command(&["set", property, value]).unwrap();
        let name = if property == "pause" {
            c"pause"
        } else {
            c"mute"
        };
        assert_eq!(p.flag(name), Some(value == "yes"));
        let until = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
                .unwrap();
            p.event(0.).unwrap();
            let changed = if property == "mute" {
                p.take_sound_changed()
            } else {
                p.take_controls_changed()
            };
            if changed && p.property(property).as_deref() == Some(value) {
                break;
            }
        }
    }

    for (key, value) in [
        ("loop-file", "inf"),
        ("loop-file", "no"),
        ("speed", "0.25"),
        ("speed", "2"),
        ("sub-font", "serif"),
        ("sub-font-size", "48"),
        ("sub-color", "#FFFFFFFF"),
        ("sub-back-color", "#80000000"),
    ] {
        p.command(&["set", key, value])
            .unwrap_or_else(|e| panic!("{key} {e}"));
        if key == "speed" {
            assert_eq!(p.number(c"speed"), value.parse::<f64>().ok());
        }
    }
    p.command(&["af", "set", "lavfi=[dynaudnorm=f=150:g=5]"])
        .unwrap();
    p.command(&["af", "clr", ""]).unwrap();
}
