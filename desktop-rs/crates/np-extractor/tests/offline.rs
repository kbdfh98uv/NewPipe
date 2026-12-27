use np_extractor::*;
use serde_json::Value;
#[test]
fn browse() {
    let data: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/browse.json")).unwrap();
    assert_eq!(videos(&data)[0].title, "Uno");
    let c = channel("UC", &data);
    assert_eq!(c.name, "Canal");
    assert_eq!(c.videos[0].id, "a");
}
#[test]
fn player() {
    let data = serde_json::from_str(include_str!("../../../tests/fixtures/player.json")).unwrap();
    let s = info(&data).unwrap();
    assert_eq!(s.tracks[0].height, 720);
    assert_eq!(s.tracks[1].mime, "audio/mp4");
    assert!(info(&Value::Null).is_err());
}
