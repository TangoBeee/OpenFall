//! What is said about one's own shortcuts in Spanish, French, German, Portuguese and Hindi, put into the
//! English words that the rest understands. Only the words around it change, never what was named.

fn cut<'a>(s: &'a str, head: &str) -> Option<&'a str> {
    s.get(..head.len()).filter(|h| h.to_lowercase() == head).map(|_| s[head.len()..].trim_start())
}
fn cut_end<'a>(s: &'a str, tail: &str) -> Option<&'a str> {
    let at = s.len().checked_sub(tail.len())?;
    s.get(at..).filter(|t| t.to_lowercase() == tail).map(|_| s[..at].trim_end())
}

pub(crate) fn shortcut(text: &str) -> Option<String> {
    let text = text.trim().trim_start_matches('¿');
    let first = text.chars().next()?.to_lowercase().next()?;
    if !"cqlwjmovebsdzarñतजमशश".contains(first) && !text.to_lowercase().contains("shortcut") && !text.contains("शॉर्टकट") { return None; }
    for head in ["cuando diga ", "cuando digo ", "cuando yo diga ", "quand je dis ", "lorsque je dis ", "wenn ich sage ", "quando eu disser ", "quando eu digo ", "quando eu falar "] {
        if let Some(rest) = cut(text, head) { return Some(format!("when I say {rest}")); }
    }
    // The verb stands after the phrase: "wenn ich Feierabend sage, spiel Musik".
    for (head, verbs) in [("wenn ich ", &["sage"][..]), ("जब मैं ", &["कहूँ", "कहूं", "बोलूँ", "बोलूं"]), ("jab main ", &["kahun", "kahoon", "kahu", "bolun", "bolu", "boloon"]), ("jab mai ", &["kahun", "kahu", "bolun", "bolu"])] {
        let Some(rest) = cut(text, head) else { continue };
        let mut at = 0;
        for word in rest.split_inclusive(' ') {
            let bare = word.trim().trim_end_matches(',').to_lowercase();
            if at > 0 && verbs.contains(&bare.as_str()) {
                let target = rest[at + word.len()..].trim_start();
                let target = ["तो ", "toh ", "to ", "dann "].iter().find_map(|w| cut(target, w)).unwrap_or(target);
                return Some(format!("when I say {}, {target}", rest[..at].trim()));
            }
            at += word.len();
        }
    }
    let plain = text.trim_end_matches(['.', '!', '?', '।']);
    for head in ["olvida el atajo ", "borra el atajo ", "elimina el atajo ", "quita el atajo ", "oublie le raccourci ", "supprime le raccourci ", "vergiss die abkürzung ", "lösche die abkürzung ", "vergiss den kurzbefehl ", "lösche den kurzbefehl ",
        "esqueça o atalho ", "esquece o atalho ", "apague o atalho ", "apaga o atalho ", "remova o atalho "] {
        if let Some(rest) = cut(plain, head) { return Some(format!("forget the shortcut {rest}")); }
    }
    for tail in [" शॉर्टकट हटाओ", " शॉर्टकट हटा दो", " shortcut hatao", " shortcut hata do"] {
        if let Some(rest) = cut_end(plain, tail) { return Some(format!("forget the shortcut {rest}")); }
    }
    matches!(plain.to_lowercase().as_str(), "cuáles son mis atajos" | "cuales son mis atajos" | "muestra mis atajos" | "mis atajos" | "quels sont mes raccourcis" | "montre mes raccourcis" | "montre-moi mes raccourcis" | "mes raccourcis"
        | "zeig meine abkürzungen" | "zeige meine abkürzungen" | "zeig meine kurzbefehle" | "zeige meine kurzbefehle" | "meine abkürzungen" | "quais são os meus atalhos" | "quais são meus atalhos" | "mostra meus atalhos" | "mostre meus atalhos" | "meus atalhos"
        | "मेरे शॉर्टकट दिखाओ" | "मेरे शॉर्टकट" | "mere shortcut dikhao" | "mere shortcuts dikhao").then(|| "show my shortcuts".into())
}

/// "Pon mi límite diario de gasto en 5 dólares": the amount as it was said, or "off".
pub(crate) fn spending(low: &str) -> Option<String> {
    const NAMES: &[&str] = &["límite diario de gasto", "límite diario de gastos", "límite de gasto diario", "límite de gastos diario", "limite de dépenses quotidienne", "limite quotidienne de dépenses", "limite de dépense quotidienne", "limite de dépenses par jour",
        "tägliches ausgabenlimit", "tägliche ausgabenlimit", "tageslimit", "ausgabenlimit pro tag", "limite diário de gastos", "limite diário de gasto", "limite de gastos diário", "रोज़ की खर्च सीमा", "रोज की खर्च सीमा", "roz ki kharch limit", "daily kharch limit", "daily spending limit"];
    let (before, name, after) = NAMES.iter().find_map(|n| low.split_once(n).map(|(a, b)| (a.trim(), *n, b.trim())))?;
    let hindi = name.contains("सीमा") || name.contains("limit") && !name.contains("limite") && !name.starts_with("täg") && !name.starts_with("tag") && !name.starts_with("aus");
    if hindi {
        if !matches!(before, "" | "मेरी" | "meri" | "mera") { return None; }
        if matches!(after, "बंद करो" | "बंद कर दो" | "हटाओ" | "हटा दो" | "band karo" | "band kar do" | "hatao" | "hata do") { return Some("off".into()); }
        return [" करो", " कर दो", " रखो", " karo", " kar do", " rakho"].iter().find_map(|t| after.strip_suffix(t)).map(money);
    }
    let (verb, own) = before.rsplit_once(' ')?;
    if !matches!(own, "mi" | "el" | "ma" | "la" | "mein" | "das" | "meu" | "o") { return None; }
    match verb {
        "quita" | "desactiva" | "apaga" | "désactive" | "supprime" | "enlève" | "lösche" | "entferne" | "desative" | "desativa" | "remova" | "remove" if after.is_empty() => Some("off".into()),
        "schalte" if after == "aus" || after == "ab" => Some("off".into()),
        "pon" | "ponga" | "fija" | "establece" | "cambia" | "mets" | "fixe" | "règle" | "setze" | "stelle" | "stell" | "setz" | "defina" | "define" | "coloque" | "coloca" | "mude" | "ponha" =>
            ["en ", "a ", "à ", "auf ", "em ", "para "].iter().find_map(|j| after.strip_prefix(j)).map(money),
        _ => None,
    }
}
fn money(s: &str) -> String {
    let s: String = s.trim().chars().map(|c| match c { '०'..='९' => char::from(b'0' + (c as u32 - '०' as u32) as u8), ',' => '.', c => c }).collect();
    ["dólares", "dólar", "dolares", "dollars", "dollar", "डॉलर"].iter().find_map(|u| s.strip_suffix(u)).map_or_else(|| s.clone(), |n| n.trim().to_string())
}

#[cfg(test)]
#[test]
fn shortcuts_and_limits_in_six_languages() {
    for (said, english) in [("Cuando diga buenos días, abre mi correo", "when I say buenos días, abre mi correo"), ("quand je dis au boulot, ouvre Notes", "when I say au boulot, ouvre Notes"),
        ("Wenn ich Feierabend sage, spiel Musik", "when I say Feierabend, spiel Musik"), ("wenn ich sage Feierabend, spiel Musik", "when I say Feierabend, spiel Musik"), ("Quando eu disser bom dia, abre o Mail", "when I say bom dia, abre o Mail"),
        ("जब मैं काम शुरू कहूँ तो Notes खोलो", "when I say काम शुरू, Notes खोलो"), ("jab main good night bolun to music band karo", "when I say good night, music band karo"),
        ("borra el atajo buenos días", "forget the shortcut buenos días"), ("Lösche die Abkürzung Feierabend.", "forget the shortcut Feierabend"), ("good night shortcut hatao", "forget the shortcut good night"), ("¿Cuáles son mis atajos?", "show my shortcuts")] {
        assert_eq!(shortcut(said).as_deref(), Some(english), "{said}");
    }
    for said in ["wenn ich morgen komme, sag Bescheid", "cuando llegue Ana, avísame", "when I say work, open notes", "quand je dis", "abre mis atajos de teclado", "jab main ghar aaun to batana"] { assert_eq!(shortcut(said), None, "{said}"); }
}
