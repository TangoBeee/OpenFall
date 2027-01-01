//! Notices that a page lays over itself: cookies, a newsletter, its app, messages to switch on.
//! Anyone sends them away without a thought, so no model is asked how. Only ever with a "no": what
//! agrees to something is left alone. A cross counts only where the words leave no doubt, because
//! one beside "Chocolate cookies" takes them out of the cart.
use super::*;

struct Topic {
    /// How such a notice is told about.
    called: &'static str,
    /// Words that only such a notice has.
    signs: &'static [&'static str],
    /// The same, so plain that a cross beside them can only close it.
    sure: &'static [&'static str],
    /// With one of these in the request it is part of the task.
    asked: &'static [&'static str],
    /// The buttons that say no to it, besides `LATER`.
    no: &'static [&'static str],
    /// The same in one word, which other things have too, such as an invitation: they count only as a
    /// real button, beside words that leave no doubt.
    short: &'static [&'static str],
}
const TOPICS: [Topic; 4] = [
    Topic {
        called: "A cookie notice",
        signs: &["use cookies", "uses cookies", "using cookies", "use of cookies", "storing of cookies", "cookies to ", "cookies and ", "cookie policy", "cookie notice", "cookie settings", "cookie preferences", "cookies help", "optional cookies",
            "your privacy", "consent", "personal data", "all cookies", "necessary cookies", "essential cookies", "cookies zu", "des cookies", "cookies pour", "cookies para", "verwenden cookies"],
        sure: &["use cookies", "uses cookies", "using cookies", "use of cookies", "storing of cookies", "optional cookies", "we value your privacy", "cookie policy", "cookie notice", "verwenden cookies", "des cookies"],
        asked: &["cookie", "cookies", "privacy", "consent"],
        short: &["reject", "decline", "refuse", "deny", "disagree", "i disagree", "ablehnen", "refuser", "rechazar", "rifiuta", "rejeitar", "weigeren"],
        no: &["reject all", "reject cookies", "reject all cookies", "reject optional cookies", "reject non-essential", "reject non-essential cookies", "reject additional cookies", "decline all", "decline cookies", "decline all cookies", "decline optional cookies",
            "refuse all", "deny all", "disagree and close", "only necessary", "necessary only", "only necessary cookies", "necessary cookies only", "use necessary cookies only", "only essential", "essential only", "only essential cookies",
            "essential cookies only", "accept only essential cookies", "accept only necessary cookies", "strictly necessary only", "continue without accepting", "continue without agreeing", "alle ablehnen", "nur notwendige cookies", "nur erforderliche cookies",
            "tout refuser", "continuer sans accepter", "rechazar todo", "rechazar todas", "rifiuta tutto", "recusar tudo", "rejeitar tudo", "alles weigeren", "odrzuć wszystkie"],
    },
    Topic {
        called: "A newsletter",
        signs: &["newsletter", "mailing list", "off your first", "off your next", "be the first to", "exclusive offers", "special offers", "sign up for emails", "sign up for our", "subscribe to our"],
        sure: &["newsletter", "mailing list", "off your first"],
        asked: &["newsletter", "newsletters", "subscribe", "subscription", "offer", "offers", "discount", "coupon", "email", "mail"],
        no: &["no thanks, i'll pay full price", "continue without discount"],
        short: &[],
    },
    Topic {
        called: "An offer of its app",
        signs: &["better in the app", "in our app", "use the app", "get the app", "get our app", "open in app", "open in the app", "download our app", "download the app", "try our app", "view in app", "faster in the app", "install our app"],
        sure: &[],
        asked: &["app", "download", "install"],
        no: &["continue in browser", "continue in the browser", "continue on web", "continue on the web", "stay in browser", "stay on web", "stay on the web", "use the website", "continue to website", "continue to mobile site"],
        short: &[],
    },
    Topic {
        called: "A question about notifications",
        signs: &["send you notifications", "send notifications", "turn on notifications", "enable notifications", "allow notifications", "get notified", "notify you", "push notifications", "receive notifications", "desktop notifications"],
        sure: &[],
        asked: &["notification", "notifications", "notify", "alert", "alerts", "reminder"],
        no: &["don't allow", "no, don't notify me"],
        short: &[],
    },
];
const LATER: [&str; 14] = ["no thanks", "no, thanks", "no thank you", "no, thank you", "not now", "not right now", "maybe later", "later", "remind me later", "ask me later", "not interested", "i'm not interested", "nein danke", "non merci"];
const CLOSE: [&str; 9] = ["×", "✕", "✖", "✗", "x", "close", "dismiss", "close dialog", "close this dialog"];

fn plain(label: &str) -> String {
    label.trim().trim_end_matches(['.', '!', '→', '›', '»', ' ']).to_lowercase().replace('’', "'")
}
/// How far apart two boxes are, across and down.
fn apart(a: [f64; 4], b: [f64; 4]) -> (f64, f64) {
    let gap = |a: f64, al: f64, b: f64, bl: f64| (b - (a + al)).max(a - (b + bl)).max(0.);
    (gap(a[0], a[2], b[0], b[2]), gap(a[1], a[3], b[1], b[3]))
}

/// The button that sends a notice away, and what that is about. `said`: what the person wants.
fn no(nodes: &[Node], said: &str) -> Option<(usize, &'static str)> {
    let said = said.to_lowercase();
    let wants: Vec<&str> = said.split(|c: char| !c.is_alphanumeric()).collect();
    let on_page = |n: &&Node| !n.toolbar && n.rect.is_some();
    for topic in TOPICS.iter().filter(|t| !t.asked.iter().any(|w| wants.contains(w))) {
        // "Cookie policy" at the foot of a page is a link, and no notice.
        let has = |signs: &[&str], n: &Node| !n.click && !n.edit && { let name = n.name.to_lowercase(); signs.iter().any(|s| name.contains(s)) };
        let beside = |signs: &[&str], b: &Node| nodes.iter().filter(on_page).any(|t| has(signs, t) && t.layer == b.layer && {
            let (across, down) = apart(t.rect.unwrap(), b.rect.unwrap());
            across <= 400. && down <= 160.
        });
        // A box to sign in or to pay in has crosses too, and it was opened for something.
        let secret = |b: &Node| nodes.iter().any(|n| n.edit && n.layer == b.layer && ["password", "card number", "phone", "mobile", "otp"].iter().any(|w| n.name.to_lowercase().contains(w) || n.role.contains(w)));
        let fits = |b: &Node| {
            let (label, on_top) = (plain(&b.name), b.layer == Some("dialog"));
            // A link in a letter or an article may look like one of these.
            let real = on_top || b.role == "button";
            topic.no.contains(&label.as_str()) && beside(topic.signs, b)
                || real && topic.short.contains(&label.as_str()) && beside(topic.sure, b)
                || real && LATER.contains(&label.as_str()) && beside(topic.signs, b) && !secret(b)
                || real && CLOSE.contains(&label.as_str()) && (on_top || topic.called == TOPICS[0].called) && beside(topic.sure, b) && !secret(b)
        };
        let buttons = || nodes.iter().enumerate().filter(|(_, n)| on_page(n) && n.click && n.enabled && !n.edit);
        // The plain "no" before the cross.
        let found = buttons().filter(|(_, b)| fits(b)).min_by_key(|(_, b)| CLOSE.contains(&plain(&b.name).as_str()));
        if let Some((i, _)) = found { return Some((i, topic.called)); }
    }
    None
}

impl Session {
    /// The controls that are in view now, by their numbers.
    pub fn in_sight(&self) -> Vec<usize> { self.node_ids.clone() }
    /// Is most of that still there?
    pub fn mostly(&self, ids: &[usize]) -> bool { ids.iter().filter(|id| self.node_ids.contains(id)).count() * 5 >= ids.len() * 4 }
    /// Send away what the page has laid over itself. Tells in one line what was done.
    pub fn clear_way(&mut self, gate: &dyn Gate) -> Result<Option<String>> {
        if self.mode != Mode::Run || self.show_only() || self.coaching() || self.approve == Approve::All || self.consent_per_app || !crate::platform::is_browser(&self.app_name()) { return Ok(None); }
        let mut told = vec![];
        for _ in 0..3 {
            let said = std::iter::once(self.user_request.as_str()).chain(self.hearings.iter().map(String::as_str)).collect::<Vec<_>>().join(" ");
            let Some((i, called)) = no(&self.nodes, &said) else { break };
            // Pressed before, and there again: that is for the model to find out.
            if !self.sent_away.insert(format!("{} {}", self.app_name(), self.nodes[i].key)) { break; }
            let (id, label) = (self.node_ids[i], self.nodes[i].name.clone());
            let done = self.run(&Step::Click { id, expect: None }, gate);
            gate.check()?;
            if !done.is_ok_and(|v| v["verified"] == true) { break; }
            told.push(format!("({called} lay over the page. It was sent away with {:?}.)", clip(label.trim(), 40)));
        }
        Ok((!told.is_empty()).then(|| told.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(role: &str, name: &str, rect: [f64; 4], layer: Option<&'static str>) -> Node { let mut n = Node::new(name, role, name, ""); (n.click, n.edit, n.rect, n.layer) = (role == "button" || role == "link", role == "textfield", Some(rect), layer); n }
    fn pressed(nodes: &[Node], said: &str) -> Option<String> { no(nodes, said).map(|(i, _)| nodes[i].name.clone()) }
    /// The words of a notice, and its buttons below them in a row.
    fn notice(words: &str, buttons: &[&str], layer: Option<&'static str>) -> Vec<Node> {
        let mut all = vec![at("heading", "24 results", [100., 100., 200., 30.], None), at("button", "Add to cart", [100., 300., 120., 30.], None), at("text", words, [100., 700., 600., 60.], layer)];
        all.extend(buttons.iter().enumerate().map(|(i, b)| at("button", b, [100. + 160. * i as f64, 780., 140., 36.], layer)));
        all
    }
    #[test]
    fn a_notice_is_sent_away_with_its_no() {
        for (words, buttons, no) in [
            ("We use cookies to improve your shopping experience.", &["Reject all", "Accept all"][..], "Reject all"),
            ("By clicking “Accept All Cookies”, you agree to the storing of cookies on your device to enhance site navigation.", &["Cookies Settings", "Reject All", "Accept All Cookies"], "Reject All"),
            ("We value your privacy. We and our partners store and access information on a device.", &["MORE OPTIONS", "DISAGREE", "AGREE"], "DISAGREE"),
            ("Before you continue: we use cookies and data to deliver and maintain our services", &["Reject all", "Accept all", "More options"], "Reject all"),
            ("Nous utilisons des cookies pour améliorer votre visite", &["Continuer sans accepter →", "Tout accepter"], "Continuer sans accepter →"),
            ("Subscribe to our newsletter", &["Subscribe", "No thanks"], "No thanks"),
            ("Get 10% off your first order!", &["Unlock my offer", "Maybe later"], "Maybe later"),
            ("This page looks better in the app", &["Open app", "Not now"], "Not now"),
            ("Turn on notifications to never miss a deal", &["Allow", "Not Now"], "Not Now"),
        ] { for layer in [None, Some("dialog")] { assert_eq!(pressed(&notice(words, buttons, layer), "find a red hoodie").as_deref(), Some(no), "{words}"); } }
        // Only a cross: enough in a box on top, and beside plain words about cookies.
        assert_eq!(pressed(&notice("Join our newsletter for 15% off", &["×", "Sign up"], Some("dialog")), "find a hoodie").as_deref(), Some("×"));
        assert_eq!(pressed(&notice("This website uses cookies.", &["Close"], None), "find a hoodie").as_deref(), Some("Close"));
    }
    #[test]
    fn what_agrees_or_belongs_to_something_else_is_left_alone() {
        for (words, buttons, layer) in [
            ("We use cookies to improve your visit.", &["Accept all", "Got it", "OK", "Manage cookies"][..], None),
            ("Karachi Bakery Chocolate cookies, 400 g", &["×", "Remove", "Close"], None), ("Karachi Bakery Chocolate cookies, 400 g", &["×", "Close"], Some("dialog")),
            ("Priya sent you a friend request", &["Accept", "Reject", "Not now"], None), ("Team meeting, Monday 10:00", &["Accept", "Decline"], None), ("Incoming call", &["Accept", "Decline"], Some("dialog")),
            ("3 changes in main.rs", &["Accept all", "Reject all"], None), ("Do you want to save this draft?", &["Save", "Close", "Not now"], Some("dialog")), ("Subscribe to our newsletter", &["×", "Subscribe"], None),
            ("Delete 3 files?", &["Delete", "No thanks"], Some("dialog")),
        ] { assert_eq!(pressed(&notice(words, buttons, layer), "find a red hoodie"), None, "{words}"); }
        // An invitation in a letter, with the usual links at its foot; and a link that only looks like a button.
        let mut letter = notice("You are invited: Design review, Monday 10:00", &["Accept", "Decline"], None);
        letter.extend([at("link", "Cookie policy", [100., 830., 90., 20.], None), at("link", "Privacy", [200., 830., 90., 20.], None)]);
        assert_eq!(pressed(&letter, "open the first mail"), None);
        let mut mail = notice("Get 10% off your first order. Subscribe to our newsletter", &[], None);
        mail.push(at("link", "Not now", [100., 780., 90., 20.], None));
        assert_eq!(pressed(&mail, "open the first mail"), None);
        // The person speaks of it: then it is a part of the task.
        for (words, buttons, said) in [("We use cookies to improve your visit.", "Reject all", "accept all cookies"), ("Subscribe to our newsletter", "No thanks", "subscribe to their newsletter with my mail"), ("Turn on notifications", "Not now", "turn on notifications here")] {
            assert_eq!(pressed(&notice(words, &["Yes", buttons], Some("dialog")), said), None, "{said}");
        }
        // Far away from the words, or in another layer, and a box to sign in.
        let mut far = notice("We use cookies on this site.", &[], None);
        far.push(at("button", "Reject", [1200., 120., 80., 30.], None));
        assert_eq!(pressed(&far, "approve the first request"), None);
        let mut login = notice("Log in for exclusive offers and 10% off your first order", &["×", "Not now"], Some("dialog"));
        login.push(at("textfield", "Password", [100., 740., 200., 30.], Some("dialog")));
        assert_eq!(pressed(&login, "show my orders"), None);
        let mut bar = notice("We use cookies on this site.", &["Reject all"], None);
        for n in &mut bar { n.toolbar = true; }
        assert_eq!(pressed(&bar, "find a hoodie"), None);
    }
}
