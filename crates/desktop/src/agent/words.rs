//! One shared word table mapping simple everyday commands in Hindi (Devanagari & Latin),
//! Spanish, French, German, and Portuguese into the canonical English form handled by
//! `early` and `shortcuts`. Words that could mean two things are left out so they go to the model.

const STOPS: &[&str] = &["stop", "stop it", "stop stop", "wait stop", "no stop", "please stop", "stop that", "stop now", "cancel", "cancel that", "cancel it", "never mind", "nevermind", "abort",
    "stopp", "halt", "anhalten", "aufhören", "hör auf", "abbrechen", "para", "para ya", "pare", "parar", "detente", "detén", "alto", "basta", "basta así", "cancela", "cancelar", "pará",
    "arrête", "arrêtez", "arrête toi", "arrête ça", "arrêtez ça", "stoppe", "annule", "annuler", "ferma", "fermati", "fermo", "annulla", "stoppen", "hou op", "annuleer", "stoppa", "sluta", "avbryt",
    "przestań", "zatrzymaj", "zatrzymaj się", "anuluj", "dur", "durdur", "iptal", "iptal et", "стоп", "остановись", "стой", "хватит", "отмена", "зупинись", "досить", "скасувати",
    "रुको", "रोको", "रुक जाओ", "रुकिए", "रोक दो", "बंद करो", "बस करो", "स्टॉप", "ruko", "roko", "rok do", "ruk jao", "band karo", "bas karo", "থামো", "நிறுத்து", "ఆపు",
    "توقف", "قف", "إلغاء", "עצור", "止めて", "とめて", "やめて", "停止", "ストップ", "キャンセル", "中止", "停", "停下", "停下来", "取消", "멈춰", "그만", "중지", "취소", "berhenti", "dừng lại"];
const STOP_NEGATIONS: &[&str] = &["don't", "dont", "not", "never", "until", "till", "mat", "मत", "नहीं", "nahi", "nahin", "no", "ne", "pas", "nicht", "não", "nao"];
const STOP_CLAUSES: &str = ".,;!?।";
const YES: &[&str] = &["yes", "sí", "oui", "ja", "sim", "हाँ", "हां", "haan"];
const NO: &[&str] = &["no", "non", "nein", "não", "nao", "नहीं", "नही", "nahi", "nahin"];

const STOP_SEPARATORS: &str = ".,;!?।-¡¿";

fn control_words(s: &str) -> impl Iterator<Item=&str> {
    s.split(|c: char| c.is_whitespace() || STOP_SEPARATORS.contains(c)).filter(|s| !s.is_empty())
}

pub fn is_stop(request: &str) -> bool {
    let text = request.to_lowercase().replace('’', "'");
    let plain = control_words(&text).collect::<Vec<_>>().join(" ");
    if STOPS.contains(&plain.as_str()) { return true; }
    let mut clauses = text.split(|c| STOP_CLAUSES.contains(c)).map(|c| control_words(c).collect::<Vec<_>>()).filter(|c| !c.is_empty());
    let (Some(first), Some(last), None) = (clauses.next(), clauses.next(), clauses.next()) else { return false; };
    first.iter().any(|w| STOP_NEGATIONS.contains(w))
        && STOPS.contains(&first.into_iter().filter(|w| !STOP_NEGATIONS.contains(w)).collect::<Vec<_>>().join(" ").as_str())
        && STOPS.contains(&last.join(" ").as_str())
}

pub fn approval(word: &str) -> Option<bool> {
    let word = word.to_lowercase();
    if NO.contains(&word.as_str()) { Some(false) }
    else if YES.contains(&word.as_str()) { Some(true) }
    else { None }
}

const WORDS: &[(&str, &str)] = &[
    // Multi-word click phrases
    ("पर क्लिक करो", "click"),
    ("पे क्लिक करो", "click"),
    ("क्लिक करो", "click"),
    ("par click karo", "click"),
    ("pe click karo", "click"),
    ("click karo", "click"),
    ("haz clic en", "click"),
    ("haga clic en", "click"),
    ("clic en", "click"),
    ("pulsa en", "click"),
    ("clique sur", "click"),
    ("cliquer sur", "click"),
    ("cliquez sur", "click"),
    ("klicke auf", "click"),
    ("klick auf", "click"),
    ("klicken auf", "click"),
    ("clica em", "click"),
    ("clicar em", "click"),
    ("clique em", "click"),
    ("clica no", "click"),
    ("clica na", "click"),
    ("clique no", "click"),
    ("clique na", "click"),
    // Multi-word scroll phrases
    ("faire défiler vers le bas", "scroll down"),
    ("faire défiler vers le haut", "scroll up"),
    ("défiler vers le bas", "scroll down"),
    ("défile vers le bas", "scroll down"),
    ("défiler vers le haut", "scroll up"),
    ("défile vers le haut", "scroll up"),
    ("desplazar hacia abajo", "scroll down"),
    ("desplaza hacia abajo", "scroll down"),
    ("desplazar hacia arriba", "scroll up"),
    ("desplaza hacia arriba", "scroll up"),
    ("nach unten scrollen", "scroll down"),
    ("nach oben scrollen", "scroll up"),
    ("rolar para baixo", "scroll down"),
    ("role para baixo", "scroll down"),
    ("rolar para cima", "scroll up"),
    ("role para cima", "scroll up"),
    ("नीचे स्क्रॉल करो", "scroll down"),
    ("ऊपर स्क्रॉल करो", "scroll up"),
    ("niche scroll karo", "scroll down"),
    ("neeche scroll karo", "scroll down"),
    ("upar scroll karo", "scroll up"),
    // Multi-word volume & mute phrases
    ("आवाज़ बंद करो", "mute sound"),
    ("आवाज बंद करो", "mute sound"),
    ("वॉल्यूम बंद करो", "mute sound"),
    ("awaz band karo", "mute sound"),
    ("volume band karo", "mute sound"),
    ("आवाज़ बढ़ाओ", "volume up"),
    ("आवाज बढ़ाओ", "volume up"),
    ("वॉल्यूम बढ़ाओ", "volume up"),
    ("awaz badhao", "volume up"),
    ("volume badhao", "volume up"),
    ("आवाज़ कम करो", "volume down"),
    ("आवाज कम करो", "volume down"),
    ("वॉल्यूम कम करो", "volume down"),
    ("awaz kam karo", "volume down"),
    ("volume kam karo", "volume down"),
    ("म्यूट करो", "mute sound"),
    ("अनम्यूट करो", "unmute sound"),
    ("mute karo", "mute sound"),
    ("unmute karo", "unmute sound"),
    ("subir el volumen", "volume up"),
    ("sube el volumen", "volume up"),
    ("bajar el volumen", "volume down"),
    ("baja el volumen", "volume down"),
    ("silenciar el sonido", "mute sound"),
    ("quitar silencio", "unmute sound"),
    ("volumen a", "volume to"),
    ("augmenter le volume", "volume up"),
    ("augmente le volume", "volume up"),
    ("baisser le volume", "volume down"),
    ("baisse le volume", "volume down"),
    ("couper le son", "mute sound"),
    ("coupe le son", "mute sound"),
    ("remettre le son", "unmute sound"),
    ("monter le son", "volume up"),
    ("baisser le son", "volume down"),
    ("volume à", "volume to"),
    ("lautstärke erhöhen", "volume up"),
    ("lautstärke verringern", "volume down"),
    ("lautstärke hoch", "volume up"),
    ("lautstärke runter", "volume down"),
    ("lautstärke auf", "volume to"),
    ("ton stumm", "mute sound"),
    ("stumm schalten", "mute sound"),
    ("ton aus", "mute sound"),
    ("ton an", "unmute sound"),
    ("aumentar o volume", "volume up"),
    ("aumenta o volume", "volume up"),
    ("diminuir o volume", "volume down"),
    ("diminui o volume", "volume down"),
    ("abaixar o volume", "volume down"),
    ("silenciar o som", "mute sound"),
    ("ativar o som", "unmute sound"),
    ("volume para", "volume to"),
    // Multi-word close & go-to phrases
    ("बंद कर दो", "close"),
    ("बंद करो", "close"),
    ("band kar do", "close"),
    ("band karo", "close"),
    // Single primary command words: open
    ("खोलो", "open"),
    ("kholo", "open"),
    ("abre", "open"),
    ("abrir", "open"),
    ("ouvre", "open"),
    ("ouvrir", "open"),
    ("ouvrez", "open"),
    ("öffne", "open"),
    ("öffnen", "open"),
    // Single primary command words: close
    ("cierra", "close"),
    ("cerrar", "close"),
    ("ferme", "close"),
    ("fermer", "close"),
    ("fermez", "close"),
    ("schließe", "close"),
    ("schließen", "close"),
    ("schliesse", "close"),
    ("schliessen", "close"),
    ("fechar", "close"),
    ("feche", "close"),
    ("cambia a", "switch to"),
    ("passe à", "switch to"),
    ("wechsle zu", "switch to"),
    ("mude para", "switch to"),
    ("पर जाओ", "switch to"),
    ("par jao", "switch to"),
    ("पे जाओ", "switch to"),
    ("pe jao", "switch to"),
    // Single primary command words: tabs & tab modifiers
    ("टैब", "tab"),
    ("pestaña", "tab"),
    ("onglet", "tab"),
    ("l'onglet", "tab"),
    ("aba", "tab"),
    ("नया", "new"),
    ("naya", "new"),
    ("nueva", "new"),
    ("nuevo", "new"),
    ("nouvel", "new"),
    ("nouveau", "new"),
    ("nouvelle", "new"),
    ("neuer", "new"),
    ("neuen", "new"),
    ("nova", "new"),
    ("novo", "new"),
    ("अगला", "next"),
    ("agla", "next"),
    ("siguiente", "next"),
    ("suivant", "next"),
    ("suivante", "next"),
    ("nächster", "next"),
    ("nächsten", "next"),
    ("nächste", "next"),
    ("próxima", "next"),
    ("próximo", "next"),
    ("proxima", "next"),
    ("proximo", "next"),
    ("पिछला", "previous"),
    ("pichla", "previous"),
    ("anterior", "previous"),
    ("précédent", "previous"),
    ("precedent", "previous"),
    ("vorheriger", "previous"),
    ("vorherigen", "previous"),
    ("vorherige", "previous"),
    ("आखिरी", "last"),
    ("aakhiri", "last"),
    ("akhiri", "last"),
    ("última", "last"),
    ("ultima", "last"),
    ("dernier", "last"),
    ("dernière", "last"),
    ("letzter", "last"),
    ("letzten", "last"),
    ("letzte", "last"),
    ("पहला", "first"),
    ("pehla", "first"),
    ("primera", "first"),
    ("premier", "first"),
    ("erster", "first"),
    ("erste", "first"),
    ("ersten", "first"),
    ("primeira", "first"),
    ("दूसरा", "second"),
    ("dusra", "second"),
    ("doosra", "second"),
    ("segunda", "second"),
    ("deuxième", "second"),
    ("zweiter", "second"),
    ("zweite", "second"),
    ("zweiten", "second"),
    ("तीसरा", "third"),
    ("teesra", "third"),
    ("tisra", "third"),
    ("tercera", "third"),
    ("troisième", "third"),
    ("dritter", "third"),
    ("dritte", "third"),
    ("dritten", "third"),
    ("terceira", "third"),
];

fn whole(phrase: &str) -> Option<&'static str> {
    Some(match phrase {
        "वापस जाओ" | "पीछे जाओ" | "wapas jao" | "peeche jao" | "back jao"
        | "ve atrás" | "volver atrás" | "reviens en arrière" | "retour en arrière"
        | "geh zurück" | "zurück" | "volte atrás" | "voltar" => "go back",
        "चलाओ" | "play karo" | "reproduce" | "reproducir" | "reprends la lecture"
        | "lecture" | "abspielen" | "reproduza" | "reproduzir" => "play",
        "पॉज़ करो" | "pause karo" | "pausa" | "pausar" | "mets en pause"
        | "pause la lecture" | "pausiere" | "pausieren" | "pause a reprodução" => "pause",
        "play pause karo" | "प्ले पॉज़ करो" | "reproducir o pausar" | "lecture pause"
        | "wiedergabe pausieren oder fortsetzen" | "reproduzir ou pausar" => "play pause",
        "fais défiler vers le bas" | "desce a página" | "baja la página" | "scroll nach unten" => "scroll down",
        "fais défiler vers le haut" | "sobe a página" | "sube la página" | "scroll nach oben" => "scroll up",
        "monte le volume" | "erhöhe die lautstärke" => "volume up",
        "diminue le volume" | "senke die lautstärke" => "volume down",
        _ => return None,
    })
}

fn timer(request: &str) -> Option<String> {
    let duration = ["pon un temporizador de ", "mets un minuteur de ", "stelle einen timer für ",
        "defina um temporizador de ", "coloque um temporizador de "].into_iter()
        .find_map(|head| request.strip_prefix(head))
        .or_else(|| [" का टाइमर लगाओ", " का टायमर लगाओ", " ka timer lagao", " ka timer set karo"].into_iter()
            .find_map(|tail| request.strip_suffix(tail)))?;
    let (n, unit) = duration.split_once(' ')?;
    let n = n.chars().map(|c| match c {
        '०'..='९' => char::from(b'0' + (c as u32 - '०' as u32) as u8),
        c => c,
    }).collect::<String>().parse::<u32>().ok().filter(|n| *n > 0 && *n <= 10_000)?;
    let unit = match unit {
        "segundo" | "segundos" | "seconde" | "secondes" | "sekunde" | "sekunden" | "सेकंड" | "second" | "seconds" => "seconds",
        "minuto" | "minutos" | "minute" | "minutes" | "minuten" | "मिनट" | "minat" => "minutes",
        "hora" | "horas" | "heure" | "heures" | "stunde" | "stunden" | "घंटा" | "घंटे" | "ghante" | "hour" | "hours" => "hours",
        _ => return None,
    };
    Some(format!("set a timer for {n} {unit}"))
}

fn search(request: &str, low: &str) -> Option<String> {
    let query = ["busca ", "busque ", "cherche ", "recherche ", "suche nach ", "procure por ", "pesquise por ", "खोजो ", "khojo "]
        .into_iter().find_map(|head| low.strip_prefix(head).and_then(|_| request.get(head.len()..)))
        .or_else(|| [" सर्च करो", " खोजो", " search karo", " khojo"].into_iter()
            .find_map(|tail| low.strip_suffix(tail).and_then(|_| request.len().checked_sub(tail.len())).and_then(|n| request.get(..n))))?;
    // A localized conjunction can introduce a second command. Accept a single query token.
    if query.is_empty() || !query.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '\u{900}'..='\u{903}' | '\u{93a}'..='\u{94f}')) { return None; }
    if ["mat", "मत", "nahi", "nahin", "नहीं", "no", "não", "nao", "nicht", "pas", "it", "this", "eso", "ça", "isso", "das", "ये", "यह"].contains(&query.to_lowercase().as_str()) { return None; }
    Some(format!("search for {query}"))
}

/// Only whole commands can authorize a shortcut.
pub fn normalize(request: &str) -> Option<String> {
    let trimmed = request.trim().trim_end_matches(['.', '!', '।']).trim();
    if trimmed.is_empty() || trimmed.contains(['"', '“', '”']) {
        return None;
    }
    use std::{collections::HashMap, sync::LazyLock};
    static PHRASES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| WORDS.iter().copied().collect());
    if trimmed.split_whitespace().take(9).count() > 8 { return None; }
    let low = trimmed.to_lowercase();
    if let Some(cmd) = whole(&low) { return Some(cmd.into()); }
    if !trimmed.contains(' ') { return None; }
    if let Some(cmd) = timer(&low).or_else(|| search(trimmed, &low)) { return Some(cmd); }
    let phrase = |s: &str| PHRASES.get(s).copied();
    if let Some(cmd @ ("scroll down" | "scroll up" | "volume up" | "volume down" | "mute sound" | "unmute sound")) = phrase(&low) {
        return Some(cmd.into());
    }
    // Only a complete command. Never translate words inside a name.
    let (first, rest) = low.split_once(' ')?;
    let (prefix, last) = low.rsplit_once(' ')?;
    let (name, tail) = trimmed.split_once(' ')?;
    let target = trimmed.rsplit_once(' ')?.1;
    if phrase(prefix) == Some("volume to") && last.parse::<u8>().is_ok_and(|n| n <= 100) {
        return Some(format!("volume to {last}"));
    }
    if let Some(verb @ ("open" | "close" | "click" | "switch to")) = phrase(prefix) {
        if matches!(last, "all" | "everything" | "them" | "it" | "this" | "that" | "not" | "no" | "mat" | "मत" | "नहीं" | "nahi" | "nahin" | "não" | "nao" | "nicht" | "pas") { return None; }
        return Some(format!("{verb} {target}"));
    }
    if let Some(verb @ ("open" | "close" | "click" | "switch to")) = phrase(rest) {
        if matches!(first, "all" | "everything" | "them" | "it" | "this" | "that" | "not" | "no" | "mat" | "मत" | "नहीं" | "nahi" | "nahin" | "não" | "nao" | "nicht" | "pas") { return None; }
        if rest.ends_with("karo") || rest.ends_with("करो") || rest.ends_with("दो") || rest.ends_with("jao") || rest.ends_with("जाओ")
            || matches!(rest, "खोलो" | "kholo" | "schließen" | "schliessen" | "öffnen") {
            return Some(format!("{verb} {name}"));
        }
    }
    if let Some((with, tab)) = rest.split_once(' ') {
        if matches!(with, "वाला" | "wala") && (tab == "tab" || phrase(tab) == Some("tab")) {
            return Some(format!("tab with {name}"));
        }
    }
    let modifier = |s| phrase(s).filter(|m| matches!(*m, "new" | "next" | "previous" | "last" | "first" | "second" | "third"));
    if rest == "tab" || phrase(rest) == Some("tab") {
        let tab = if rest == "tab" { tail } else { "tab" };
        return Some(format!("{} {tab}", modifier(first)?));
    }
    if phrase(first) == Some("tab") { return Some(format!("{} tab", modifier(rest)?)); }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immediate_control_words_match_the_mac_bar() {
        const MAC: &str = include_str!("../../../../native/macos/Meaning.swift");
        const ANSWER: &str = include_str!("../../../../native/macos/Answer.swift");
        let check = |src: &str, name: &str, words: &[&str]| {
            let array = src.split_once(&format!("let {name}: Set<String> = [")).unwrap().1.split_once(']').unwrap().0;
            let swift: std::collections::BTreeSet<_> = array.split('"').skip(1).step_by(2).collect();
            assert_eq!(swift, words.iter().copied().collect(), "{name}");
        };
        let literal = |src: &'static str, lead: &str| src.split_once(lead).unwrap().1.split_once('"').unwrap().0;
        check(MAC, "stops", STOPS);
        check(MAC, "stopNegations", STOP_NEGATIONS);
        check(ANSWER, "directYes", YES);
        check(ANSWER, "directNo", NO);
        assert_eq!(literal(MAC, "let stopClauses = \""), STOP_CLAUSES);
        assert_eq!(literal(MAC, "let stopSeparators = \""), STOP_SEPARATORS);
        for said in ["¡Para!", "arrête-toi", "não", "nein", "non", "नहीं", "nahin", "roko", "रोको", "hör auf", "pare",
            "mat roko, ruko", "मत रोको। रुको।"] {
            assert!(is_stop(said) || approval(said) == Some(false), "{said}");
        }
        for said in ["mat roko", "मत रोको", "don't stop", "ne t'arrête pas", "nicht stoppen", "não pare", "no pares",
            "para mañana", "type hello, stop", "say \"stop\""] {
            assert!(!is_stop(said) && approval(said).is_none(), "{said}");
        }
        for yes in ["sí", "oui", "ja", "sim", "हाँ", "haan"] {
            assert_eq!(crate::mcp::Answer::read(&format!("\u{1}{yes} 2")), Some((2, crate::mcp::Answer::Yes)));
        }
        for no in ["no", "non", "nein", "não", "नहीं", "nahi"] {
            assert_eq!(crate::mcp::Answer::read(&format!("\u{1}{no} 2")), Some((2, crate::mcp::Answer::No)));
        }
    }

    #[test]
    fn localized_search_and_media_require_complete_commands() {
        for (request, expected) in [
            ("खोजो Quartz", "search for Quartz"), ("Quartz search karo", "search for Quartz"), ("busca Quartz", "search for Quartz"),
            ("cherche Quartz", "search for Quartz"), ("suche nach Quartz", "search for Quartz"), ("pesquise por Quartz", "search for Quartz"),
            ("पॉज़ करो", "pause"), ("pause karo", "pause"), ("pausa", "pause"), ("mets en pause", "pause"), ("pausiere", "pause"), ("pausar", "pause"),
            ("वापस जाओ", "go back"), ("wapas jao", "go back"), ("ve atrás", "go back"), ("reviens en arrière", "go back"),
            ("geh zurück", "go back"), ("volte atrás", "go back"),
        ] { assert_eq!(normalize(request).as_deref(), Some(expected), "{request}"); }
        for request in ["mat search karo", "busca Quartz y cierra", "pausa si puedes", "ne reviens pas", "3 minute ka timer mat lagao"] {
            assert!(normalize(request).is_none(), "{request}");
        }
        assert_eq!(normalize("İstanbul search karo").as_deref(), Some("search for İstanbul"));
    }

    #[test]
    fn normalizes_all_five_languages_from_one_table() {
        for (src, want) in [
            // Hindi (Devanagari & Latin)
            ("Notes खोलो", "open Notes"),
            ("Notes kholo", "open Notes"),
            ("Notes बंद करो", "close Notes"),
            ("Notes band karo", "close Notes"),
            ("नीचे स्क्रॉल करो", "scroll down"),
            ("niche scroll karo", "scroll down"),
            ("Save पर क्लिक करो", "click Save"),
            ("Save pe click karo", "click Save"),
            ("नया टैब", "new tab"),
            ("naya tab", "new tab"),
            ("तीसरा टैब", "third tab"),
            ("Roadmap वाला टैब", "tab with Roadmap"),
            ("आवाज़ बढ़ाओ", "volume up"),
            ("awaz badhao", "volume up"),
            ("आवाज़ बंद करो", "mute sound"),
            // Spanish
            ("abre Notes", "open Notes"),
            ("cierra Notes", "close Notes"),
            ("desplazar hacia abajo", "scroll down"),
            ("haz clic en Save", "click Save"),
            ("nueva pestaña", "new tab"),
            ("pestaña siguiente", "next tab"),
            ("subir el volumen", "volume up"),
            ("volumen a 50", "volume to 50"),
            // French
            ("ouvre Notes", "open Notes"),
            ("ferme Notes", "close Notes"),
            ("défiler vers le bas", "scroll down"),
            ("clique sur Save", "click Save"),
            ("nouvel onglet", "new tab"),
            ("onglet précédent", "previous tab"),
            ("couper le son", "mute sound"),
            // German
            ("öffne Notes", "open Notes"),
            ("schließe Notes", "close Notes"),
            ("Tab schließen", "close Tab"),
            ("nach unten scrollen", "scroll down"),
            ("klicke auf Save", "click Save"),
            ("neuer Tab", "new Tab"),
            ("dritter Tab", "third Tab"),
            ("Lautstärke erhöhen", "volume up"),
            ("Lautstärke auf 40", "volume to 40"),
            // Portuguese
            ("abrir Notes", "open Notes"),
            ("fechar Notes", "close Notes"),
            ("rolar para baixo", "scroll down"),
            ("clica em Save", "click Save"),
            ("nova aba", "new tab"),
            ("próxima aba", "next tab"),
            ("aumentar o volume", "volume up"),
            ("silenciar o som", "mute sound"),
        ] {
            assert_eq!(normalize(src).as_deref(), Some(want), "{src}");
        }
    }

    #[test]
    fn ambiguous_and_english_inputs_return_none() {
        for s in [
            "open Notes",
            "scroll down",
            "para",
            "band",
            "son",
            "auf",
            "zu",
            "aus",
            "an",
            "chalu",
            "roko",
            "piche",
            "alto",
            "bajo",
        ] {
            assert_eq!(normalize(s), None, "{s}");
        }
    }
}

#[test]
fn ordinary_words_are_not_commands() {
    for s in ["please explain abre", "do not open Notes kholo", "abre Notes and delete it", "open the onglet", "fecha Calendar", "cierra all", "niche", "premier"] {
        assert_eq!(normalize(s), None, "{s}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Follow<'a> { Little, More, Much, Back, Again, Reverse, Undo, Next, Same(&'a str) }

impl Follow<'_> {
    pub(crate) fn factor(self) -> Option<f64> {
        use Follow::*;
        Some(match self {
            Little => 1./3., More | Again => 1., Much => 2., Back | Reverse => -0.5, Undo => -1.,
            Next | Same(_) => return None,
        })
    }
}

pub(crate) fn follow(s: &str) -> Option<Follow<'_>> {
    use Follow::*;
    Some(match s {
        "a bit more" | "bit more" | "a little more" | "little more" | "a little bit more" | "slightly more" |
        "थोड़ा और" | "थोड़ा और" | "thoda aur" | "un poco más" | "un peu plus" | "etwas mehr" | "ein bisschen mehr" | "um pouco mais" => Little,
        "more" | "some more" | "और" | "aur" | "más" | "plus" | "mehr" | "mais" => More,
        "much more" | "a lot more" | "बहुत और" | "और ज़्यादा" | "aur zyada" | "bahut aur" | "mucho más" | "beaucoup plus" | "viel mehr" | "muito mais" => Much,
        "too much" | "a bit back" | "bit back" | "a little back" | "little back" | "a little bit back" | "back a bit" | "back a little" |
        "ज़्यादा हो गया" | "ज्यादा हो गया" | "थोड़ा पीछे" | "zyada ho gaya" | "thoda peeche" | "demasiado" | "un poco atrás" |
        "trop" | "un peu en arrière" | "zu viel" | "ein bisschen zurück" | "demais" | "um pouco para trás" => Back,
        "again" | "once more" | "do that again" | "फिर से" | "दोबारा" | "phir se" | "dobara" | "otra vez" | "encore" | "nochmal" | "noch einmal" | "de novo" => Again,
        "the other way" | "other way" | "उल्टी दिशा में" | "ulti disha mein" | "al revés" | "dans l’autre sens" | "dans l'autre sens" | "andersrum" | "ao contrário" => Reverse,
        "undo that" | "इसे वापस करो" | "ise wapas karo" | "deshaz eso" | "annule ça" | "mach das rückgängig" | "desfaça isso" => Undo,
        "the next one" | "next one" | "अगला वाला" | "agla wala" | "el siguiente" | "la siguiente" | "le suivant" | "la suivante" | "das nächste" | "o próximo" | "a próxima" => Next,
        _ => {
            let name = ["same for ", "the same for ", "lo mismo para ", "pareil pour ", "la même chose pour ", "das gleiche für ", "o mesmo para "]
                .iter().find_map(|prefix| s.strip_prefix(prefix)).or_else(|| s.strip_suffix(" के लिए भी")).or_else(|| s.strip_suffix(" ke liye bhi"))?;
            if name.trim().is_empty() { return None; } Same(name.trim())
        }
    })
}

#[test]
fn followup_languages() {
    use Follow::*;
    for row in [
        ["थोड़ा और","और","और ज़्यादा","थोड़ा पीछे","फिर से","उल्टी दिशा में","इसे वापस करो","अगला वाला","x के लिए भी"],
        ["thoda aur","aur","aur zyada","thoda peeche","phir se","ulti disha mein","ise wapas karo","agla wala","x ke liye bhi"],
        ["un poco más","más","mucho más","demasiado","otra vez","al revés","deshaz eso","el siguiente","lo mismo para x"],
        ["un peu plus","plus","beaucoup plus","trop","encore","dans l'autre sens","annule ça","le suivant","pareil pour x"],
        ["etwas mehr","mehr","viel mehr","zu viel","nochmal","andersrum","mach das rückgängig","das nächste","das gleiche für x"],
        ["um pouco mais","mais","muito mais","demais","de novo","ao contrário","desfaça isso","o próximo","o mesmo para x"],
    ] {
        assert_eq!(row.map(follow), [Little,More,Much,Back,Again,Reverse,Undo,Next,Same("x")].map(Some));
    }
    for words in ["no more","more milk","again and send","same for "] { assert!(follow(words).is_none()); }
}
