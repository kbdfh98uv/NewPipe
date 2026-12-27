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
            url,
            mime: "audio/wav".into(),
            height: 0,
            bitrate: 0,
        }],
        None,
    )
    .unwrap();
    p.wait().unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert!(worker.is_finished());
    worker.join().unwrap();
}
