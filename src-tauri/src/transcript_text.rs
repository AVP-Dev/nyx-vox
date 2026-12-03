use regex::Regex;
use std::sync::OnceLock;

fn words() -> &'static Regex {
    static WORD: OnceLock<Regex> = OnceLock::new();
    WORD.get_or_init(|| {
        Regex::new(r"\p{N}+(?:[,.]\p{N}+)+|[\p{L}\p{M}\p{N}]+(?:[._/@'-][\p{L}\p{M}\p{N}]+)*[+#]*")
            .expect("valid transcript token regex")
    })
}

fn normalize_spoken_decimals(text: &str) -> String {
    static DECIMAL: OnceLock<Regex> = OnceLock::new();
    let decimal = DECIMAL.get_or_init(|| {
        let digit = "ноль|нуль|один|одна|два|две|три|четыре|пять|шесть|семь|восемь|девять";
        Regex::new(&format!(
            r"(?i)\b(\d+|{digit})\s+запятая\s+((?:{digit})(?:\s+(?:{digit}))*)\b"
        ))
        .expect("valid spoken decimal regex")
    });
    decimal
        .replace_all(text, |matches: &regex::Captures<'_>| {
            let integer =
                spoken_digit(&matches[1]).map_or_else(|| matches[1].to_owned(), str::to_owned);
            let fraction: String = matches[2]
                .split_whitespace()
                .filter_map(spoken_digit)
                .collect();
            format!("{integer},{fraction}")
        })
        .into_owned()
}

fn spoken_digit(word: &str) -> Option<&'static str> {
    match word.to_lowercase().as_str() {
        "ноль" | "нуль" => Some("0"),
        "один" | "одна" => Some("1"),
        "два" | "две" => Some("2"),
        "три" => Some("3"),
        "четыре" => Some("4"),
        "пять" => Some("5"),
        "шесть" => Some("6"),
        "семь" => Some("7"),
        "восемь" => Some("8"),
        "девять" => Some("9"),
        _ => None,
    }
}

pub fn prepare_transcript(raw: &str) -> String {
    let envelope = raw
        .trim_start()
        .starts_with('{')
        .then(|| serde_json::from_str::<serde_json::Value>(raw).ok())
        .flatten();
    let text = envelope
        .as_ref()
        .and_then(|value| {
            value["content"]
                .as_str()
                .filter(|text| !text.is_empty())
                .or_else(|| value["text"].as_str().filter(|text| !text.is_empty()))
        })
        .unwrap_or(raw);
    let text = text.trim_end_matches(char::is_whitespace);
    let text = text.trim_end_matches('\u{fffd}').trim_end();
    let text = normalize_spoken_decimals(text);
    let cleaned =
        crate::utils::strip_filler_phrases(&crate::utils::clean_repetitive_phrases(&text));
    crate::transliteration::fix_transliterations(&cleaned)
}

pub fn verify_refinement(original: &str, formatted: String) -> Result<String, String> {
    let before = words()
        .find_iter(original)
        .map(|token| token.as_str().to_lowercase());
    let after = words()
        .find_iter(&formatted)
        .map(|token| token.as_str().to_lowercase());
    if !formatted.trim().is_empty() && before.eq(after) {
        Ok(formatted)
    } else {
        Err("FORMATTER_CHANGED_TEXT".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_dropped_provider_names_and_replaced_technical_terms() {
        let source = "Я говорил Eleven Labs и Bigmatic, а ещё C++";
        assert!(verify_refinement(source, "Я говорил и Bigmatic, а ещё C++.".into()).is_err());
        assert!(verify_refinement(
            source,
            "Я говорил Eleven Labs и Speechmatics, а ещё C++.".into()
        )
        .is_err());
        assert!(
            verify_refinement(source, "Я говорил Eleven Labs и Bigmatic, а ещё C.".into()).is_err()
        );
    }

    #[test]
    fn accepts_case_punctuation_and_line_breaks() {
        let source = "это ElevenLabs а это Bigmatic";
        let formatted = "Это ElevenLabs,\nа это Bigmatic.".to_string();
        assert_eq!(verify_refinement(source, formatted.clone()), Ok(formatted));
    }

    #[test]
    fn drops_empty_artifacts_and_preserves_dictated_numbers() {
        assert_eq!(prepare_transcript("..."), "");
        assert_eq!(prepare_transcript("Спасибо за просмотр"), "");
        assert_eq!(prepare_transcript("205"), "205");
        assert_eq!(prepare_transcript("Заказ 205 �"), "Заказ 205");
        assert_eq!(prepare_transcript("В этой комнате"), "В этой комнате");
    }

    #[test]
    fn keeps_zeros_in_spoken_decimals_and_repeated_numbers() {
        assert_eq!(
            prepare_transcript("Ноль запятая ноль ноль восемь."),
            "0,008."
        );
        assert_eq!(prepare_transcript("Порог 0,008."), "Порог 0,008.");
        assert_eq!(
            prepare_transcript("Код ноль ноль восемь"),
            "Код ноль ноль восемь"
        );
        assert_eq!(prepare_transcript("Код 00 00 8"), "Код 00 00 8");
        assert_eq!(prepare_transcript("привет привет мир"), "привет мир");
    }

    #[test]
    fn formatter_cannot_drop_zeros_or_split_a_decimal() {
        assert!(verify_refinement("Порог 0,008", "Порог 0,08.".into()).is_err());
        assert!(verify_refinement("Порог 0,008", "Порог 0 008.".into()).is_err());
        assert!(verify_refinement("порог 0,008", "Порог 0,008.".into()).is_ok());
    }

    #[test]
    fn supports_legacy_text_envelopes() {
        assert_eq!(
            prepare_transcript(r#"{"text":"Я использую ElevenLabs"}"#),
            prepare_transcript("Я использую ElevenLabs")
        );
    }

    #[test]
    fn normalizes_enveloped_and_plain_transcripts_the_same_way() {
        assert_eq!(
            prepare_transcript(r#"{"content":"Обсуждаем ElevenLabs и Bigmatic"}"#),
            prepare_transcript("Обсуждаем ElevenLabs и Bigmatic")
        );
    }
}
