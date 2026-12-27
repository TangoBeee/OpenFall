//! One shared word table mapping simple everyday commands in Hindi (Devanagari & Latin),
//! Spanish, French, German, and Portuguese into the canonical English form handled by
//! `early` and `shortcuts`. Words that could mean two things are left out so they go to the model.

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

/// Only whole commands can authorize a shortcut.
pub fn normalize(request: &str) -> Option<String> {
    let trimmed = request.trim().trim_end_matches(['.', '!', '।']).trim();
    if trimmed.is_empty() || trimmed.contains(['"', '“', '”']) {
        return None;
    }
    use std::{collections::HashMap, sync::LazyLock};
    static PHRASES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| WORDS.iter().copied().collect());
    if !trimmed.contains(' ') || trimmed.split_whitespace().take(7).count() > 6 { return None; }
    let low = trimmed.to_lowercase();
    let phrase = |s: &str| PHRASES.get(s).copied();
    if let Some(cmd @ ("scroll down" | "scroll up" | "volume up" | "volume down" | "mute sound" | "unmute sound")) = phrase(&low) {
        return Some(cmd.into());
    }
    // Only a complete command. Never translate words inside a name.
    let (first, rest) = low.split_once(' ')?;
    let (prefix, last) = low.rsplit_once(' ')?;
    let (name, tail) = trimmed.split_once(' ')?;
    let target = trimmed.rsplit_once(' ')?.1;
    if phrase(prefix) == Some("volume to") && last.parse::<u8>().ok()? <= 100 {
        return Some(format!("volume to {last}"));
    }
    if let Some(verb @ ("open" | "close" | "click")) = phrase(prefix) {
        if matches!(last, "all" | "everything" | "them" | "it" | "this" | "that" | "not" | "no") { return None; }
        return Some(format!("{verb} {target}"));
    }
    if let Some(verb @ ("open" | "close" | "click")) = phrase(rest) {
        if matches!(first, "all" | "everything" | "them" | "it" | "this" | "that" | "not" | "no") { return None; }
        if rest.ends_with("karo") || rest.ends_with("करो") || rest.ends_with("दो")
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
