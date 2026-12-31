use super::SubconsciousPrimer;

fn memories() -> Vec<(String, String, String)> {
    vec![
        (
            "mem-1".to_owned(),
            "Осенний вечер".to_owned(),
            "осенью мы гуляли по тихому парку и говорили о тёплом чае".to_owned(),
        ),
        (
            "mem-2".to_owned(),
            "Тёплый чай".to_owned(),
            "вечером после долгой прогулки мы пили чай с мёдом и лимоном".to_owned(),
        ),
        (
            "mem-3".to_owned(),
            "Код компилятора".to_owned(),
            "модуль сборки проверяет синтаксис и ошибки типов".to_owned(),
        ),
    ]
}

#[test]
fn weak_seed_spreads_to_neighbor_and_surfaces_without_keyword_hit() {
    let mut primer = SubconsciousPrimer::new();
    let memories = memories();
    let mut surfaced = None;
    for step in 1..=8_u64 {
        let result = primer.observe(step * 1_000, "осенью", &memories);
        if result.as_ref().is_some_and(|item| item.node_id == "mem-2") {
            surfaced = result;
            break;
        }
        if step == 1 {
            assert!(
                result.is_none() || result.as_ref().is_some_and(|item| item.node_id == "mem-1"),
                "unexpected first surfacing"
            );
        }
    }
    assert!(surfaced.is_some(), "neighbor memory never resonated");
    if let Some(item) = surfaced {
        assert!(item.title.contains("чай") || item.snippet.contains("чай"));
        assert!(item.activation_milli >= 550);
    }
}

#[test]
fn activation_decays_in_silence_and_returns_null_when_nothing_resonates() {
    let mut primer = SubconsciousPrimer::new();
    let memories = memories();
    let _ = primer.observe(1_000, "осенью", &memories);
    let quiet = primer.observe(15_000, "совершенно посторонний набор слов", &memories);
    assert!(quiet.is_none());
    let quiet_later = primer.observe(45_000, "и снова тишина", &memories);
    assert!(quiet_later.is_none());
}
