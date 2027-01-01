use crate::engine::session::{Desktop, FocusedText, Replacement, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command { Start, Stop, Line, Paragraph, Scratch }

const ROWS: &[&str] = &[
    "type what I say|stop typing|new line|new paragraph|scratch that",
    "schreib was ich sage|hör auf zu schreiben|neue zeile|neuer absatz|streich das",
    "escribe lo que digo|deja de escribir|nueva línea|nuevo párrafo|borra eso",
    "écris ce que je dis|arrête d’écrire|nouvelle ligne|nouveau paragraphe|efface ça",
    "scrivi quello che dico|smetti di scrivere|nuova riga|nuovo paragrafo|cancella quello",
    "digite o que eu disser|pare de digitar|nova linha|novo parágrafo|apague isso",
    "typ wat ik zeg|stop met typen|nieuwe regel|nieuwe alinea|schrap dat",
    "skriv vad jag säger|sluta skriva|ny rad|nytt stycke|stryk det",
    "pisz co mówię|przestań pisać|nowa linia|nowy akapit|usuń to",
    "söylediklerimi yaz|yazmayı bırak|yeni satır|yeni paragraf|bunu sil",
    "пиши что я говорю|перестань печатать|новая строка|новый абзац|удали это",
    "пиши що я кажу|припини друкувати|новий рядок|новий абзац|видали це",
    "जो मैं बोलूं लिखो|लिखना बंद करो|नई लाइन|नया पैराग्राफ|इसे मिटाओ",
    "jo main bolun likho|likhna band karo|nayi line|naya paragraph|ise mitao",
    "আমি যা বলি লেখো|লেখা বন্ধ করো|নতুন লাইন|নতুন অনুচ্ছেদ|এটা মুছে দাও",
    "நான் சொல்வதை எழுது|எழுதுவதை நிறுத்து|புதிய வரி|புதிய பத்தி|அதை நீக்கு",
    "నేను చెప్పేది రాయి|రాయడం ఆపు|కొత్త పంక్తి|కొత్త పేరా|అది తొలగించు",
    "اكتب ما أقول|توقف عن الكتابة|سطر جديد|فقرة جديدة|احذف ذلك",
    "כתוב מה שאני אומר|הפסק להקליד|שורה חדשה|פסקה חדשה|מחק את זה",
    "私の言うことを入力して|入力をやめて|改行|新しい段落|今のを消して",
    "输入我说的话|停止输入|换行|新段落|删掉刚才的",
    "내가 하는 말을 입력해|입력 중지|줄 바꿈|새 단락|방금 말한 거 지워",
    "ketik apa yang saya katakan|berhenti mengetik|baris baru|paragraf baru|hapus itu",
    "gõ những gì tôi nói|dừng nhập|dòng mới|đoạn mới|xóa cái đó"
];

fn key(text: &str) -> String {
    text.to_lowercase().replace('’', "'").split(|c: char| c.is_whitespace() || ".,!?।。！？،".contains(c))
        .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn command(text: &str) -> Option<Command> {
    use Command::*;
    static WORDS: std::sync::OnceLock<std::collections::HashMap<String, Command>> = std::sync::OnceLock::new();
    WORDS.get_or_init(|| {
        let mut map: std::collections::HashMap<String, Command> = ROWS.iter().flat_map(|row| row.split('|').map(key)
            .zip([Start, Stop, Line, Paragraph, Scratch])).collect();
        for alias in ["type for me", "start typing"] {
            map.insert(key(alias), Start);
        }
        map
    }).get(&key(text)).copied()
}

#[cfg(any(test, target_os = "android"))]
pub fn start_phrases() -> Vec<String> {
    let mut out: Vec<String> = ROWS.iter().filter_map(|row| row.split('|').next().map(key)).collect();
    out.push(key("type for me"));
    out.push(key("start typing"));
    out
}

fn joined(c: char) -> bool {
    matches!(c as u32, 0xe00..=0xe7f | 0x3040..=0x30ff | 0x3400..=0x9fff | 0x20000..=0x323af)
}

fn format(said: &str, after: &str) -> String {
    let mut text = String::new();
    for (i,line) in said.replace("\r\n","\n").split(['\n','\r','\u{2028}','\u{2029}']).enumerate() {
        if i > 0 { text.push('\n'); }
        for word in line.split_whitespace() {
            // "um" is also a word, in German and Portuguese: then no comma follows it.
            let bare = word.trim_matches(|c: char| c.is_ascii_punctuation() || "。！？、，".contains(c)).to_lowercase();
            if matches!(bare.as_str(), "uh" | "umm" | "uhh") || bare == "um" && bare.len() < word.len() { continue; }
            if let Some(prev) = text.chars().next_back() {
                if prev != '\n' && !(joined(prev) && word.starts_with(joined)) { text.push(' '); }
            }
            text.push_str(word);
        }
    }
    let Some(first) = text.chars().next() else { return text };
    if text.contains(|c: char| c.is_control() && c != '\n') { return String::new(); }
    if after.trim_end_matches(|c: char| c.is_whitespace() && !matches!(c,'\n'|'\r')).chars().next_back()
        .is_none_or(|c| ".!?。！？।\n\r".contains(c)) {
        text.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    }
    if after.chars().next_back().is_some_and(|c| !c.is_whitespace() && !joined(c) && !"([{‘“/—-。！？、，".contains(c))
        && !joined(first) && !".,?!:;)]}’。！？、，\n".contains(first) { text.insert(0, ' '); }
    text
}

#[cfg(any(test, windows, target_os = "linux"))]
pub const COPIED_LINE: &str = "Focus changed · Copied to clipboard";

#[cfg(any(test, windows, target_os = "linux"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteOutcome {
    Wrote(String),
    Copied(String),
}

pub struct Writer {
    field: usize,
    blind: Option<(String, Option<(usize,std::time::Instant)>)>,
    undo: Option<(FocusedText, usize, String)>,
    #[cfg(any(test, windows, target_os = "linux"))]
    copied: String,
}

impl Writer {
    pub fn capture(desk: &mut dyn Desktop) -> Result<Self> {
        if !desk.in_front() { return Err("Focus changed".into()); }
        let (field,blind) = match desk.focused_text() {
            Some(f) if f.secure => return Err("Typing unavailable".into()),
            Some(f) => (f.field,None),
            #[cfg(any(test, windows, target_os = "linux"))]
            None => (desk.dictation_keys(None,"",0)?,Some((String::new(),None))),
            #[cfg(target_os = "android")]
            None => return Err("Tap a text field first.".into()),
        };
        Ok(Self {
            field,
            blind,
            undo: None,
            #[cfg(any(test, windows, target_os = "linux"))]
            copied: String::new(),
        })
    }

    #[cfg(any(test, windows, target_os = "linux"))]
    pub fn write_or_copy(&mut self, desk: &mut dyn Desktop, said: &str) -> Result<WriteOutcome> {
        let cmd = command(said);
        if cmd == Some(Command::Stop) { return Ok(WriteOutcome::Wrote(String::new())); }
        if !self.copied.is_empty() {
            return Ok(self.append_copied(cmd, said));
        }
        match self.write(desk, said) {
            Ok(text) => Ok(WriteOutcome::Wrote(text)),
            Err(err) => {
                if desk.focused_text().is_some_and(|f| f.secure) { return Err(err); }
                Ok(self.append_copied(cmd, said))
            }
        }
    }

    #[cfg(any(test, windows, target_os = "linux"))]
    fn append_copied(&mut self, cmd: Option<Command>, said: &str) -> WriteOutcome {
        let words = match cmd {
            Some(Command::Scratch) | Some(Command::Stop) => return WriteOutcome::Wrote(String::new()),
            Some(Command::Line) => "\n".into(),
            Some(Command::Paragraph) => "\n\n".into(),
            _ => format(said, &self.copied),
        };
        if words.is_empty() { return WriteOutcome::Wrote(String::new()); }
        self.copied.push_str(&words);
        WriteOutcome::Copied(self.copied.clone())
    }

    pub fn write(&mut self, desk: &mut dyn Desktop, said: &str) -> Result<String> {
        #[cfg(any(test, windows, target_os = "linux"))]
        if let Some((prefix, last)) = &mut self.blind {
            if !desk.in_front() { return Err("Focus changed".into()); }
            let idle = desk.user_idle();
            if last.is_some_and(|(_, at)| idle.is_some_and(|idle| idle <= at.elapsed())) {
                *last = None;
                prefix.clear();
            }
            let words = match command(said) {
                Some(Command::Scratch) => {
                    if idle.is_none() { return Ok("Can’t undo".into()); }
                    let Some((start,_)) = last.take() else { return Ok("Can’t undo".into()) };
                    let count = prefix[start..].chars().count();
                    desk.dictation_keys(Some(self.field),"",count)?;
                    prefix.truncate(start);
                    return Ok("Removed".into());
                }
                Some(Command::Line) => "\n".into(),
                Some(Command::Paragraph) => "\n\n".into(),
                Some(Command::Stop) => return Ok(String::new()),
                _ => format(said,prefix),
            };
            if !words.is_empty() {
                desk.dictation_keys(Some(self.field),&words,0)?;
                *last = Some((prefix.len(),std::time::Instant::now()));
                prefix.push_str(&words);
            }
            return Ok(words);
        }
        #[cfg(target_os = "android")]
        let _ = &self.blind;
        let mut field = focused(desk)?;
        if field.field != self.field { return Err("Focus changed".into()); }
        let start = field.range.start;
        let words = match command(said) {
            Some(Command::Scratch) => {
                let Some((expected, from, old)) = self.undo.take() else { return Ok("Can’t undo".into()) };
                if field != expected { return Ok("Can’t undo".into()); }
                desk.set_text_range(&field, from..start)?;
                field.range = from..start;
                insert(desk, &field, &old)?;
                return Ok("Removed".into());
            }
            Some(Command::Line) => "\n".into(),
            Some(Command::Paragraph) => "\n\n".into(),
            Some(Command::Stop) => return Ok(String::new()),
            _ => format(said, &field.text[..start]),
        };
        if words.is_empty() { return Ok(words); }
        insert(desk, &field, &words)?;
        let old = field.text[field.range.clone()].to_owned();
        field.text.replace_range(field.range, &words);
        let end = start + words.len();
        field.range = end..end;
        self.undo = Some((field, start, old));
        Ok(words)
    }
}

fn focused(desk: &mut dyn Desktop) -> Result<FocusedText> {
    if !desk.in_front() { return Err("Focus changed".into()); }
    desk.focused_text().filter(|f| !f.secure && f.text.get(f.range.clone()).is_some())
        .ok_or_else(|| "Typing unavailable".into())
}

pub(crate) fn already_inserted(before: &FocusedText, words: &str, after: &FocusedText) -> bool {
    if after.field != before.field || after.secure { return false; }
    if before.text.get(before.range.clone()).is_none() { return false; }
    let mut expected = before.text.clone();
    expected.replace_range(before.range.clone(), words);
    expected != before.text && after.text == expected
}

fn insert(desk: &mut dyn Desktop, field: &FocusedText, words: &str) -> Result<()> {
    for method in [Replacement::Selected, Replacement::Dictation] {
        if !desk.in_front() { return Err("Focus changed".into()); }
        match desk.replace_selection(field, words, method) {
            Ok(true) => {
                // Keys arrive a little later than they are sent, and the next sentence needs the text as it then is.
                let began = std::time::Instant::now();
                while method == Replacement::Dictation && began.elapsed().as_millis() < 800
                    && !desk.focused_text().is_some_and(|after| already_inserted(field, words, &after)) {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                return Ok(());
            }
            Ok(false) => {
                if desk.focused_text().is_some_and(|after| already_inserted(field, words, &after)) {
                    return Ok(());
                }
            }
            Err(err) => {
                if desk.focused_text().is_some_and(|after| already_inserted(field, words, &after)) {
                    return Ok(());
                }
                return Err(err);
            }
        }
    }
    Err("Typing unavailable".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::session::{Node, Op};

    #[test]
    fn same_words_and_format_as_mac() {
        let swift = include_str!("../../../../native/macos/Listening.swift");
        assert!(swift.contains(&format!("\"{COPIED_LINE}\"")));
        let table = swift.split_once("private static let commands = [").unwrap().1.split_once("].reduce").unwrap().0;
        assert_eq!(table.lines().map(|l| l.trim().trim_matches([',','"'])).filter(|s| !s.is_empty()).collect::<Vec<_>>(), ROWS);
        for row in ROWS {
            for (i,word) in row.split('|').enumerate() { assert_eq!(command(word).unwrap() as usize, i); }
        }
        assert_eq!(command("Type what I say."), Some(Command::Start));
        assert_eq!(command("Type for me."), Some(Command::Start));
        assert_eq!(command("Start typing!"), Some(Command::Start));
        assert!(start_phrases().contains(&"type for me".to_string()));
        assert!(start_phrases().contains(&"start typing".to_string()));
        assert_eq!(command("arrête d'écrire"), Some(Command::Stop));
        assert_eq!(command("type what is on the list into the note"), None);
        for (said, after, expected) in [("hello\nworld","","Hello\nworld"),("你 好 日 本 ก ข","文","你好日本กข"),
            ("blue","(","blue"), ("blue","a\n  ","Blue"), ("uh, um.","a",""), ("次","文。","次"), ("umbrella","","Umbrella"), ("Wir treffen uns um acht","","Wir treffen uns um acht"), ("um, hello","","Hello")] {
            assert_eq!(format(said,after),expected);
        }
    }

    struct Paper { field: FocusedText, front: bool, error: bool, attempts: usize }
    impl Desktop for Paper {
        fn app(&self) -> String { "Paper".into() }
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
        fn read(&mut self) -> Result<Vec<Node>> { unreachable!() }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
        fn in_front(&self) -> bool { self.front }
        fn focused_text(&mut self) -> Option<FocusedText> { (self.field.field != 0).then(|| self.field.clone()) }
        fn user_idle(&self) -> Option<std::time::Duration> {
            Some(std::time::Duration::from_secs(if self.error { 0 } else { 60 }))
        }
        fn dictation_keys(&mut self, field: Option<usize>, words: &str, erase: usize) -> Result<usize> {
            if self.field.secure || !self.front { return Err("blocked".into()); }
            if let Some(id) = field {
                assert_eq!(id,3);
                self.attempts += 1;
                for _ in 0..erase { self.field.text.pop(); }
                self.field.text.push_str(words);
            }
            Ok(3)
        }
        fn set_text_range(&mut self, _: &FocusedText, range: std::ops::Range<usize>) -> Result<()> {
            self.field.range = range;
            Ok(())
        }
        fn replace_selection(&mut self, f: &FocusedText, words: &str, method: Replacement) -> Result<bool> {
            assert_eq!(f,&self.field);
            self.attempts += 1;
            if self.error { return Err("uncertain".into()); }
            if method == Replacement::Selected { return Ok(false); }
            self.field.text.replace_range(f.range.clone(),words);
            let end = f.range.start + words.len();
            self.field.range = end..end;
            Ok(true)
        }
    }

    #[test]
    fn unreadable_text_is_sent_once() {
        let mut d = Paper { field: FocusedText { field: 0, text: "old".into(), range: 0..0, secure: false, plain_edit: false },
            front: true, error: false, attempts: 0 };
        let mut w = Writer::capture(&mut d).unwrap();
        w.write(&mut d,"blue").unwrap();
        w.write(&mut d,"pond").unwrap();
        assert_eq!(d.field.text,"oldBlue pond");
        w.write(&mut d,"scratch that").unwrap();
        assert_eq!(d.field.text,"oldBlue");
        w.write(&mut d,"sky").unwrap();
        d.error = true;
        assert_eq!(w.write(&mut d,"scratch that").unwrap(),"Can’t undo");
        d.field.secure = true;
        assert!(w.write(&mut d,"secret").is_err());
        assert_eq!(d.attempts,4);
    }

    #[test]
    fn only_retry_a_clean_refusal() {
        let mut d = Paper { field: FocusedText { field: 1, text: "🌻 old".into(), range: 5..8, secure: false, plain_edit: true },
            front: true, error: false, attempts: 0 };
        let mut w = Writer::capture(&mut d).unwrap();
        w.write(&mut d,"blue").unwrap();
        assert_eq!(d.field.text,"🌻 blue");
        w.write(&mut d,"scratch that").unwrap();
        assert_eq!(d.field.text,"🌻 old");
        w.write(&mut d,"new paragraph").unwrap();
        assert_eq!(d.field.text,"🌻 old\n\n");
        d.field.text.push('x');
        assert_eq!(w.write(&mut d,"scratch that").unwrap(),"Can’t undo");
        d.front = false;
        assert!(w.write(&mut d,"outside").is_err());
        d.front = true;
        d.field.secure = true;
        assert!(w.write(&mut d,"secret").is_err());
        d.field.secure = false;
        d.field.field = 2;
        assert!(w.write(&mut d,"another").is_err());
        d.field.field = 1;
        d.error = true;
        assert!(w.write(&mut d,"once").is_err());
        assert_eq!(d.attempts,7);
    }

    #[test]
    fn failed_insert_falls_back_to_clipboard_unless_secure() {
        let mut d = Paper { field: FocusedText { field: 1, text: "hi".into(), range: 2..2, secure: false, plain_edit: true },
            front: true, error: false, attempts: 0 };
        let mut w = Writer::capture(&mut d).unwrap();
        assert_eq!(w.write_or_copy(&mut d, "there").unwrap(), WriteOutcome::Wrote(" there".into()));
        // Focus moves away: words are kept for the clipboard and subsequent phrases append.
        d.front = false;
        assert_eq!(w.write_or_copy(&mut d, "more").unwrap(), WriteOutcome::Copied("More".into()));
        assert_eq!(w.write_or_copy(&mut d, "words").unwrap(), WriteOutcome::Copied("More words".into()));
        assert_eq!(w.write_or_copy(&mut d, "scratch that").unwrap(), WriteOutcome::Wrote(String::new()));
        assert_eq!(w.write_or_copy(&mut d, "stop typing").unwrap(), WriteOutcome::Wrote(String::new()));

        // Insertion error on a non-secure field also falls back to clipboard.
        let mut d = Paper { field: FocusedText { field: 1, text: "".into(), range: 0..0, secure: false, plain_edit: true },
            front: true, error: true, attempts: 0 };
        let mut w = Writer::capture(&mut d).unwrap();
        assert_eq!(w.write_or_copy(&mut d, "saved").unwrap(), WriteOutcome::Copied("Saved".into()));

        // Password fields never copy.
        let mut d = Paper { field: FocusedText { field: 1, text: "".into(), range: 0..0, secure: false, plain_edit: true },
            front: true, error: false, attempts: 0 };
        let mut w = Writer::capture(&mut d).unwrap();
        d.field.secure = true;
        assert!(w.write_or_copy(&mut d, "secret").is_err());
    }

    #[test]
    fn late_insert_does_not_double_type() {
        struct Late { field: FocusedText, return_err: bool, attempts: usize }
        impl Desktop for Late {
            fn app(&self) -> String { "Late".into() }
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn open(&mut self, _: &str) -> Result<()> { unreachable!() }
            fn read(&mut self) -> Result<Vec<Node>> { unreachable!() }
            fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { unreachable!() }
            fn in_front(&self) -> bool { true }
            fn focused_text(&mut self) -> Option<FocusedText> { Some(self.field.clone()) }
            fn replace_selection(&mut self, f: &FocusedText, words: &str, method: Replacement) -> Result<bool> {
                self.attempts += 1;
                assert!(method == Replacement::Selected, "must not try a second way when text is already there");
                // The other app applied the edit late, after returning false or timing out.
                self.field.text.replace_range(f.range.clone(), words);
                let end = f.range.start + words.len();
                self.field.range = end..end;
                if self.return_err { Err("timed out".into()) } else { Ok(false) }
            }
        }
        for return_err in [false, true] {
            let mut d = Late { field: FocusedText { field: 1, text: "hi".into(), range: 2..2, secure: false, plain_edit: true },
                return_err, attempts: 0 };
            let mut w = Writer::capture(&mut d).unwrap();
            assert_eq!(w.write_or_copy(&mut d, "there").unwrap(), WriteOutcome::Wrote(" there".into()));
            assert_eq!(d.field.text, "hi there");
            assert_eq!(d.attempts, 1);
        }
    }
}
