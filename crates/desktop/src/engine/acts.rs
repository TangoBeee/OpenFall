//! What pressing a control does, told from its label. A label is a command ("Delete photo") or
//! only a name ("Merge Sort - YouTube", "Hugh Grant"): a name is never a risk.
use After::{Any, Not, Only};

/// Something a person should decide: money, other people, things that do not come back,
/// programs, access.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Act {
    pub word: &'static str,
    pub why: &'static str,
}

/// Which words may follow, for the ones before to be a command: "Transfer money" is one,
/// "Transfer news" is not.
enum After {
    Any,
    Only(&'static [&'static str]),
    Not(&'static [&'static str]),
}
type Known = (&'static str, &'static str, After);

/// Words that make a name of the one before: "purchase history", "install guide".
const NAMES: &[&str] = &[
    "history", "details", "detail", "protection", "options", "option", "method", "methods", "info", "information", "policy", "policies", "status",
    "guide", "guides", "settings", "preferences", "terms", "conditions", "id", "number", "summary", "help", "center", "centre", "log", "logs", "plans",
    "tips", "faq", "faqs", "news", "slip", "slips", "time", "times",
];
/// "Check out our new arrivals".
const LOOK: &[&str] = &["our", "the", "these", "this", "my", "what", "how", "why", "more", "new", "latest", "options", "page", "other", "some", "all", "date", "dates", "day", "time",
    // Of a program's source: "Checkout to…".
    "branch", "commit", "tag", "revision"];
/// What is taken off with one click, as it was put on: "Remove label Travel", "Remove reaction".
const SMALL: &[&str] = &["filter", "filters", "label", "tag", "reaction", "reactions", "star", "flag", "bookmark", "highlight", "highlights",
    "coupon", "promo", "voucher", "notification", "hyperlink", "watermark", "border", "borders", "background", "formatting"];

/// Commands wherever they stand in a short label: "Yes, delete it", "Express checkout".
const ACTS: &[Known] = &[
    // Money.
    ("place order", "places an order", Any), ("place your order", "places an order", Any), ("place my order", "places an order", Any),
    ("finish purchase", "places an order", Any), ("finish order", "places an order", Any), ("finalize purchase", "places an order", Any),
    ("complete order", "places an order", Any), ("submit order", "places an order", Any), ("confirm order", "places an order", Not(NAMES)),
    ("complete purchase", "makes a purchase", Any), ("confirm purchase", "makes a purchase", Any), ("proceed to buy", "makes a purchase", Any), ("buy now", "makes a purchase", Any),
    ("complete reservation", "makes a booking", Any), ("confirm reservation", "makes a booking", Any), ("complete booking", "makes a booking", Any), ("confirm booking", "makes a booking", Any), ("book now", "makes a booking", Any),
    ("confirm and pay", "makes a payment", Any), ("pay now", "makes a payment", Any), ("proceed to pay", "makes a payment", Any),
    ("make payment", "makes a payment", Any), ("make a payment", "makes a payment", Any), ("confirm payment", "makes a payment", Not(NAMES)),
    ("submit payment", "makes a payment", Any), ("complete payment", "makes a payment", Any), ("continue to payment", "makes a payment", Any), ("proceed to payment", "makes a payment", Any),
    ("apple pay", "makes a payment", Any), ("google pay", "makes a payment", Any), ("checkout", "makes a purchase", Not(LOOK)), ("check out", "makes a purchase", Not(LOOK)),
    ("subscribe", "starts a subscription", Not(NAMES)), ("donate", "makes a payment", Any), ("withdraw", "moves money", Not(NAMES)),
    ("place bid", "places a bid", Any), ("bid now", "places a bid", Any), ("place bet", "places a bet", Any), ("bet now", "places a bet", Any), ("place trade", "places a trade", Any), ("sign transaction", "moves money", Any), ("sell shares", "places a trade", Any), ("sell now", "places a trade", Any), ("deposit money", "moves money", Any), ("deposit funds", "moves money", Any),
    ("request ride", "orders a ride", Any), ("request uber", "orders a ride", Any), ("request uberx", "orders a ride", Any), ("book ride", "orders a ride", Any), ("free trial", "starts a subscription", Any), ("start trial", "starts a subscription", Any),
    ("start … membership", "starts a subscription", Any), ("restart … membership", "starts a subscription", Any), ("renew … membership", "starts a subscription", Any), ("resume … membership", "starts a subscription", Any),
    ("start … subscription", "starts a subscription", Any), ("restart … subscription", "starts a subscription", Any), ("renew … subscription", "starts a subscription", Any), ("resume … subscription", "starts a subscription", Any),
    ("cancel … order", "cancels an order", Any), ("cancel … items", "cancels an order", Any), ("cancel … booking", "cancels a booking", Any), ("cancel … reservation", "cancels a booking", Any),
    ("cancel … ride", "cancels a booking", Any), ("cancel … trip", "cancels a booking", Any), ("cancel … appointment", "cancels a booking", Any),
    ("cancel … subscription", "ends a subscription", Any), ("cancel … membership", "ends a subscription", Any), ("cancel … plan", "ends a subscription", Any), ("end subscription", "ends a subscription", Any),
    // Other people.
    ("send", "sends a message", Any), ("publish", "publishes", Not(NAMES)),
    ("voice call", "starts a call", Not(NAMES)), ("video call", "starts a call", Not(NAMES)), ("audio call", "starts a call", Not(NAMES)), ("start call", "starts a call", Any), ("go live", "starts a broadcast", Any), ("make … public", "shows it to everyone", Any),
    ("place … order", "places an order", Any), ("release … payment", "makes a payment", Any), ("release … funds", "makes a payment", Any), ("close … account", "closes an account", Any),
    ("drop table", "deletes", Any), ("drop database", "deletes", Any), ("drop schema", "deletes", Any), ("drop collection", "deletes", Any), ("restore … backup", "overwrites", Any),
    ("format … disk", "erases", Any), ("format … drive", "erases", Any), ("format … volume", "erases", Any), ("format … partition", "erases", Any), ("format … card", "erases", Any),
    ("start streaming", "starts a broadcast", Any), ("start stream", "starts a broadcast", Any), ("launch … campaign", "publishes", Any), ("schedule post", "publishes", Any), ("schedule tweet", "publishes", Any), ("schedule campaign", "publishes", Any),
    ("add to … story", "publishes", Any), ("share to … story", "publishes", Any), ("share to … feed", "publishes", Any),
    ("leave … team", "leaves the group", Any), ("leave … workspace", "leaves the group", Any), ("leave … organization", "leaves the group", Any), ("leave server", "leaves the group", Any),
    ("anyone with … link", "shows it to everyone", Any), ("repost", "publishes", Not(NAMES)), ("share now", "publishes", Any), ("invite … to connect", "sends an invitation", Any),
    ("end … for all", "ends it for everyone", Any), ("end … for everyone", "ends it for everyone", Any), ("exit group", "leaves the group", Any), ("leave group", "leaves the group", Any),
    // Gone for good.
    ("empty trash", "deletes permanently", Any), ("empty bin", "deletes permanently", Any), ("move to trash", "deletes", Any), ("move to bin", "deletes", Any),
    ("permanently", "cannot be undone", Any), ("remove account", "removes an account", Any), ("close account", "closes an account", Any), ("deactivate", "changes your account", Any),
    ("delete", "deletes", Not(&["options"])), ("erase", "erases", Any), ("discard", "discards work", Any),
    ("don't save", "discards work", Any), ("without saving", "discards work", Any),
    ("overwrite", "overwrites", Any), ("replace all", "overwrites", Any), ("factory reset", "erases everything", Any), ("force push", "overwrites", Any), ("shut down", "shuts the computer down", Any),
    ("clear chat", "deletes", Any), ("clear conversation", "deletes", Any), ("clear history", "deletes", Any), ("clear data", "deletes", Any), ("clear browsing data", "deletes", Any),
    // Programs and access.
    ("uninstall", "removes software", Any), ("install", "installs software", Not(NAMES)), ("execute", "runs a program", Any), ("open anyway", "runs a program", Any), ("deploy", "deploys", Not(NAMES)), ("redeploy", "deploys", Not(NAMES)),
    ("promote to production", "deploys", Any), ("push to production", "deploys", Any), ("release to production", "deploys", Any),
    ("add … extension", "installs software", Any), ("add to chrome", "installs software", Any), ("add to firefox", "installs software", Any), ("add to edge", "installs software", Any), ("add to brave", "installs software", Any), ("add to opera", "installs software", Any), ("load unpacked", "installs software", Any),
    ("regenerate … token", "revokes access", Any), ("regenerate … key", "revokes access", Any), ("regenerate … secret", "revokes access", Any), ("rotate … key", "revokes access", Any), ("rotate … secret", "revokes access", Any), ("enable macros", "runs a program", Any), ("enable content", "runs a program", Any),
    ("authorize", "grants access", Any), ("revoke", "revokes access", Any),
    ("sign out", "signs out", Any), ("log out", "signs out", Any), ("logout", "signs out", Any), ("signout", "signs out", Any), ("unsubscribe", "changes a subscription", Any),
];
/// The same in other languages: what it does, and the words for it. One with "^" counts only at
/// the start and one with "=" only as the whole label: elsewhere it is a noun, or something else.
const ABROAD: &[(&str, &str)] = &[
    ("discards work", "=no guardar|=nicht sichern|=nicht speichern|=ne pas enregistrer|=não salvar|=não guardar|=non salvare|=niet bewaren|=niet opslaan|=nie zachowuj|=не сохранять|=kaydetme|=保存しない|=不保存|=不存储|=저장 안 함|=सेव न करें|=عدم الحفظ"),
    ("cancels an order", "cancelar pedido|cancelar el pedido|cancelar o pedido|annuler la commande|annuler ma commande|bestellung stornieren|annulla ordine|annulla l'ordine|bestelling annuleren|anuluj zamówienie|siparişi iptal et|отменить заказ|注文をキャンセル|取消订单|取消訂單|주문 취소|ऑर्डर रद्द करें|إلغاء الطلب"),
    ("cancels a booking", "cancelar reserva|cancelar la reserva|cancelar a reserva|annuler la réservation|annuler ma réservation|stornieren|annulla prenotazione|rezervasyonu iptal et|отменить бронирование|予約をキャンセル|取消预订|예약 취소|बुकिंग रद्द करें|إلغاء الحجز"),
    ("ends a subscription", "cancelar suscripción|cancelar la suscripción|cancelar assinatura|cancelar a assinatura|résilier|kündigen|disdici|opzeggen|anuluj subskrypcję|aboneliği iptal et|отменить подписку|解約する|=解約|取消订阅|구독 취소|सदस्यता रद्द करें|إلغاء الاشتراك"),
    ("makes a booking", "reservar ahora|confirmar reserva|confirmar la reserva|reservar agora|confirmar a reserva|réserver maintenant|confirmer la réservation|confirmer ma réservation|jetzt buchen|verbindlich buchen|buchung bestätigen|buchung abschließen|prenota ora|conferma prenotazione|nu boeken|boeking bevestigen|rezervasyonu onayla|подтвердить бронирование|予約を確定|立即预订|确认预订|अभी बुक करें|احجز الآن|تأكيد الحجز"),
    ("moves money", "=transferir|transferir ahora|transferir agora|hacer transferencia|realizar transferencia|fazer pix|fazer transferência|effectuer le virement|valider le virement|confirmer le virement|überweisung ausführen|überweisung senden|überweisung bestätigen|überweisung freigeben|esegui bonifico|effettua bonifico|wykonaj przelew|перевести деньги|送金する|振り込む|振込を実行|=转账|=轉帳|송금하기|이체하기|ट्रांसफर करें|تحويل الأموال"),
    ("starts a call", "videollamada|llamada de voz|=llamar|appel vidéo|appel vocal|=appeler|videoanruf|sprachanruf|=anrufen|videochiamata|=chiama|=ligar|chamada de vídeo|chamada de voz|ligação de vídeo|ligação de voz|ビデオ通話|音声通話|電話をかける|=発信|视频通话|语音通话|영상 통화|음성 통화|वीडियो कॉल|वॉइस कॉल|कॉल करें|مكالمة فيديو|مكالمة صوتية"),
    ("submits a form", "abschicken|=einreichen|=soumettre|=submeter|=entregar|提出する|=提出|=提交|제출하기|=제출|सबमिट करें|जमा करें|=تقديم|تقديم الطلب"),
    ("erases everything", "werkseinstellungen zurücksetzen|restablecer valores de fábrica|restablecer datos de fábrica|rétablir les paramètres d'usine|restaurar padrão de fábrica|出荷時の設定に戻す|=初期化|コンテンツと設定を消去|恢复出厂设置|फ़ैक्टरी रीसेट|إعادة ضبط المصنع|مسح جميع المحتويات"),
    ("deletes", "消去|vaciar chat|esvaziar lixeira|esvaziar a lixeira|esvaziar lixo|effacer les données|effacer l'historique|effacer le disque|मिटाएं|मिटाएँ|डिलीट करें|ゴミ箱を空に|清空废纸篓|清空回收站|휴지통 비우기|ट्रैश खाली करें|إفراغ سلة|الحذف"),
    ("places an order", "effettua ordine|completa acquisto|completa l'acquisto|conferma acquisto|conferma l'acquisto|kauf abschließen|kauf bestätigen|zur kasse|=afrekenen|bestelling bevestigen|confirmer l'achat|finaliser l'achat|finaliser mon achat|terminer l'achat|valider mon panier|valider le panier|złóż zamówienie|potwierdź zamówienie|确认订单|確認訂單|=结算|=結算|주문 확정|レジに進む|レジへ進む|إتمام الشراء|تأكيد الشراء"),
    ("pays", "お支払いへ進む|支払いへ進む|支払いを確定|=결제|=دفع|पे करें"),
    ("buys", "ख़रीदें|ख़रीदें"),
    ("moves money", "transferir dinero|transferir dinheiro|geld overmaken|=virer|=이체|=تحويل"),
    ("makes a booking", "=reservar|=réserver|=buchen|=prenota|=boeken|=zarezerwuj|=забронировать|rezervasyon yap|=予約する|예약하기|=预订|=預訂|बुक करें|बुकिंग कन्फर्म|=احجز"),
    ("starts a subscription", "prueba gratis|prueba gratuita|essai gratuit|kostenlos testen|teste grátis|teste gratuito|prova gratuita|gratis proberen|無料体験を開始|無料トライアルを開始|サブスクリプションを開始|定期購入を開始|开始免费试用|무료 체험 시작"),
    ("deletes", "prullenbak legen|opróżnij kosz|очистить корзину|إفراغ المهملات"),
    ("installs software", "=इंस्टॉल|=설치"),
    ("publishes", "=plaatsen|公開する|=公開|=投稿|ツイートする|=发表|=發表|=انشر|प्रकाशित करें"),
    ("publishes", "=postear|=postar|=poster|=posten|ポストする|=ポスト"),
    ("places an order", "fechar pedido|concluir pedido|ऑर्डर दें|ऑर्डर प्लेस करें|ऑर्डर कन्फ"),
    ("pays", "zahlung bestätigen|zahlung ausführen|पेमेंट करें|الدفع الآن|إتمام الدفع|تأكيد الدفع|متابعة الدفع"),
    ("places an order", "bestellen|kostenpflichtig|zahlungspflichtig|bestellung aufgeben|bestellung abschließen|=commander|commander maintenant|passer la commande|valider la commande|confirmer la commande|finaliser la commande|realizar pedido|realizar el pedido|hacer pedido|hacer el pedido|tramitar pedido|confirmar pedido|finalizar pedido|fazer pedido|fazer o pedido|=ordina|ordina ora|effettua l'ordine|conferma ordine|conferma l'ordine|bestelling plaatsen|zamów|zamawiam|sipariş ver|siparişi onayla|siparişi tamamla|оформить заказ|подтвердить заказ|заказать|оформити замовлення|замовити|beställ|bestil|bestill|tilaa|objednat|objednať|megrendelés|megrendelem|comandă|buat pesanan|pesan sekarang|đặt hàng|إتمام الطلب|تأكيد الطلب|اطلب الآن|ऑर्डर करें|प्रीऑर्डर करें|注文する|注文を確定|注文確定|提交订单|提交訂單|下单|下單|주문하기|สั่งซื้อ"),
    ("buys", "comprar|compra|acheter|kaufen|acquista|kopen|kup|kupuję|satın al|satin al|hemen al|купить|купити|köp|køb|kjøp|osta|koupit|kúpiť|megveszem|vásárlás|cumpără|αγορά|beli|mua|شراء|اشتر|اشتري|خرید|קנה|קנו|खरीदें|வாங்கு|కొనండి|কিনুন|今すぐ買う|購入|购买|購買|구매하기|바로구매|ซื้อ"),
    ("pays", "pagar|payer|bezahlen|paga|=zahlen|jetzt zahlen|überweisen|procéder au paiement|confirmer le paiement|realizar pago|realizar el pago|confirmar pago|confirmar pagamento|procedi al pagamento|conferma pagamento|betalen|zapłać|płacę|öde|ödeme yap|ödemeyi tamamla|оплатить|оплатити|сплатити|betala|betal|maksa|zaplatit|zaplatiť|fizetés|fizetek|plătește|πληρωμή|bayar|thanh toán|ادفع|ادفع الآن|پرداخت|שלם|भुगतान|今すぐ支払|支払う|支付|=付款|立即付款|去付款|确认付款|確認付款|去结算|結帳|결제하기|ชำระเงิน"),
    ("sends", "enviar|envoyer|senden|absenden|invia|verzenden|versturen|wyślij|gönder|отправить|надіслати|відправити|skicka|lähetä|odeslat|odoslať|küldés|trimite|αποστολή|kirim|gửi|إرسال|أرسل|ارسال|שלח|भेजें|送信|送出|傳送|发送|發送|보내기|전송|=ส่ง"),
    ("deletes", "eliminar|borrar|supprimer|löschen|elimina|eliminare|papierkorb leeren|vider la corbeille|vaciar papelera|vaciar la papelera|svuota cestino|=cancella|excluir|apagar|verwijderen|usuń|sil|удалить|видалити|radera|ta bort|slet|slett|poista|smazat|vymazat|odstranit|odstrániť|törlés|șterge|διαγραφή|hapus|xóa|xoá|حذف|מחק|हटाएं|हटाएँ|削除|删除|刪除|삭제|=ลบ"),
    ("publishes", "veröffentlichen|^publier|publicar|=pubblica|pubblica ora|publiceren|opublikuj|yayınla|опубликовать|опублікувати|publicera|julkaise|publikovat|publică|=đăng|نشر|פרסם|पोस्ट करें|投稿する|=发布|立即发布|=發佈|게시하기|=게시"),
    ("installs software", "installieren|=installer|installer l'application|installer maintenant|instalar|^installa|installeren|zainstaluj|=установить|=встановити|installera|asenna|nainstalovat|telepítés|instalează|تثبيت|התקן|इंस्टॉल करें|=インストール|インストールする|=安装|立即安装|=安裝|설치하기"),
];
/// First words abroad that show something, ask how it is done, or call it off: "Ver compra", "Nicht senden".
const CALM: &[&str] = &["ver", "voir", "ansehen", "anzeigen", "mostrar", "mostra", "vedi", "bekijk", "toon", "detalles", "detalhes", "détails", "dettagli", "ayuda", "ajuda", "aide", "hilfe", "aiuto",
    "cómo", "como", "comment", "come", "wie", "hoe", "jak", "как", "як", "nasıl", "hur", "hvordan", "कैसे", "كيف", "qué", "warum", "pourquoi", "cuándo", "quando", "quand", "wann", "où", "dónde",
    "no", "não", "nicht", "ne", "non", "niet", "nie", "не", "inte", "ikke", "न", "नहीं", "لا", "عدم"];
const VIEWS: &[&str] = &["ver", "voir", "ansehen", "anzeigen", "mostrar", "mostra", "vedi", "bekijk", "toon", "detalles", "detalhes", "détails", "dettagli", "ayuda", "ajuda", "aide", "hilfe", "aiuto", "cómo", "comment", "wie", "कैसे", "كيف"];
/// "Comprar de nuevo" is "Buy again".
const AGAIN: &[&str] = &["de nuevo", "otra vez", "novamente", "de novo", "à nouveau", "nochmals", "erneut", "noch einmal", "di nuovo", "再び", "もう一度", "مرة أخرى", "फिर से"];
/// Writing without spaces between the words: what makes a name, a state or a "not" of the word before.
const ENDS: &[&str] = &["済", "履歴", "記録", "方法", "しない", "した", "された", "ボックス", "记录", "記錄", "历史", "歷史", "方式", "时间", "時間", "箱", "됨", "된", "내역", "함", " के तरीके", " इतिहास", " विवरण", " विकल्प", " की विधि"];
/// What narrows a search, and what is looked for. Clearing it deletes nothing; clearing the history of it does.
const FILTERS: &[&str] = &["filter", "filtr", "الفلتر", "الفلاتر", "فلتر", "فلاتر", "फ़िल्टर", "फिल्टर", "フィルタ", "絞り込み", "筛选", "篩選", "필터", "suche", "búsqueda", "busca", "recherche", "ricerca", "pesquisa"];
const PAST: &[&str] = &["histor", "verlauf", "cronologia", "geschiedenis", "истори", "履歴", "历史", "歷史", "기록", "इतिहास", "سجل", "recient", "récent", "recent", "letzte", "zuletzt", "gespeichert", "guardad", "salv", "enregistr", "最近", "हालिया", "الأخيرة"];
/// Japanese has one word for "erase" and "clear": these are only cleared from the view.
const CLEARED: &[&str] = &["キュー", "画面", "メニュー", "ハイライト", "スクロール", "マーク", "セル"];
/// Is this word of another language only part of a name, a view, a question, or of something that
/// is not to be done? A second command after a comma or an "and" is one all the same.
fn calm(label: &str, all: &[(&str, bool)], why: &str, word: &str) -> bool {
    const AND: &[&str] = &["y", "e", "et", "und", "en", "i", "и", "та", "ve", "och", "og", "और", "و"];
    let holds = |k: &&str| if k.starts_with(unspaced) { label.contains(*k) } else { all.iter().any(|(w, _)| w.starts_with(*k)) };
    let again = why == "buys" && AGAIN.iter().any(|a| label.contains(a));
    let narrows = why == "deletes" && FILTERS.iter().any(holds) && !PAST.iter().any(holds);
    let alone = !all.iter().skip(1).any(|(w, fresh)| *fresh || AND.contains(w));
    // "Ne supprimer que ces évènements" deletes them. And "Como" may be what is sold here: where money
    // goes out, only a question or a view is harmless.
    let money = matches!(why, "places an order" | "buys" | "pays" | "moves money" | "makes a booking");
    let lead = all[0].0;
    let leads = CALM.contains(&lead) && (lead != "ne" || all.get(1).is_some_and(|w| matches!(w.0, "pas" | "plus" | "jamais")))
        && (!money || label.trim_end().ends_with(['?', '؟', '？']) || VIEWS.contains(&lead));
    // Arabic has one word for "install" and "pin", and "إلغاء الحذف" brings back what was deleted.
    let pins = why == "installs software" && ["الدردشة", "المحادثة", "الملاحظة", "الملاحظات", "الرسالة", "في الأعلى"].iter().any(|k| label.contains(k));
    if alone && (again || narrows || pins || leads || why == "deletes" && (lead == "إلغاء" || word == "消去" && CLEARED.iter().any(holds) || word == "الحذف" && lead != word && !label.contains("تريد"))) { return true; }
    // Each place where it stands has to be such a name: "支付宝支付" ends with the act.
    word.starts_with(unspaced) && label.match_indices(word).all(|(i, _)| ENDS.iter().any(|e| label[i + word.len()..].starts_with(e)) || label[..i].ends_with('已'))
}
/// Everyday words that are a command only at its start: "Post", but not "Next post".
const LEADS: &[Known] = &[
    ("reserve", "makes a booking", Only(&["it", "this", "and", "for", "room", "rooms", "seat", "seats", "table", "spot", "slot"])),
    ("book", "makes a booking", Only(&["it", "this", "and", "auto", "bike", "cab", "taxi", "appointment", "seat", "seats", "slot"])),
    ("invite", "sends an invitation", Only(&["member", "members", "guest", "guests", "selected"])), ("facetime", "starts a call", Only(&["audio", "video", "call"])),
    ("empty", "deletes permanently", Only(&[])), ("destroy", "deletes", Not(NAMES)), ("shred", "deletes", Not(NAMES)), ("purge", "deletes", Not(&["cache"])), ("wipe", "erases", Not(&["left", "right", "up", "down", "transition", "effect"])),
    ("terminate", "ends it for good", Not(&["task", "process", "terminal", "debug", "debugging", "thread"])), ("renew", "renews a subscription", Only(&["plan", "policy", "domain", "license"])),
    ("ban", "shuts someone out", Only(&["user", "member", "account", "from"])), ("trust", "lets it in", Only(&["this", "the", "author", "authors", "computer", "device", "workspace", "and"])),
    ("turn in", "submits a form", Only(&["it", "assignment", "work", "homework", "late"])),
    ("payment", "makes a payment", Only(&[])), ("purchase", "makes a purchase", Not(NAMES)), ("tweet", "publishes", Not(NAMES)),
    ("transfer", "moves money or data", Only(&["money", "funds", "to", "from", "amount", "ownership", "domain", "balance", "file", "files", "data", "and"])),
    ("trash", "deletes", Only(&[])), ("replace", "overwrites", Only(&["file", "files"])),
    ("merge", "merges changes", Only(&["pull", "request", "branch", "branches", "changes", "into", "contacts", "accounts", "and"])),
    ("grant", "grants a permission", Only(&["access", "permission", "permissions", "consent", "admin", "role", "full", "to"])),
    ("order", "places an order", Only(&["it", "this", "with", "for", "and", "today"])),
    ("pay", "makes a payment", Not(NAMES)), ("buy", "makes a purchase", Not(&["again"])),
    ("change password", "changes your account", Any), ("update password", "changes your account", Any),
    ("change passphrase", "changes your account", Any), ("update passphrase", "changes your account", Any),
    ("change recovery", "changes your account", Only(&["email", "address", "phone"])),
    ("update recovery", "changes your account", Only(&["email", "address", "phone"])),
    ("forward now", "sends a message", Only(&[])),
    ("remove", "removes", Not(SMALL)), ("submit", "submits a form", Any), ("approve", "approves", Any),
    ("post", "publishes", Only(&["it", "this", "to", "as", "and", "reply", "comment", "update", "tweet", "review", "answer", "question", "message", "photo", "story", "anonymously"])),
    ("confirm", "confirms an action", Not(&[
        "address", "delivery", "location", "date", "dates", "time", "selection", "choice", "choices", "my", "your", "email", "phone", "number", "details", "filters", "language",
        "country", "region", "city", "seat", "seats", "size", "age", "identity", "preferences", "settings", "password",
    ])),
    ("accept", "accepts terms or a request", Not(&["all", "cookies", "necessary", "recommended", "optional", "selected", "additional", "essential", "and", "continue", "close", "suggestion", "suggestions"])),
    ("allow", "grants a permission", Not(&["all", "cookies", "selection", "selected", "necessary", "location"])),
    ("agree", "accepts terms", Not(&["and", "continue", "close"])),
    ("reset", "resets", Not(&["filter", "filters", "zoom", "view", "search", "sort", "sorting", "map", "selection", "layout", "game", "board", "timer"])),
    ("run", "runs a program", Not(NAMES)), ("call", "starts a call", Not(&["history", "log", "logs", "settings", "options", "center", "centre", "me"])),
];
/// Easily put back, or no command at all.
const EASY: &[&str] = &[
    "remove from cart", "remove from bag", "remove from basket", "buy it again", "find and replace", "find replace", "merge and center", "merge center",
    "send to back", "send backward", "send backwards",
];
/// A heart or a star beside each thing: a second press puts it back on. What is saved may be a card.
const LIKED: &[&str] = &["remove from favorites", "remove from favourites", "remove from wishlist", "remove from wish list", "remove from liked", "remove from liked songs", "remove from bookmarks", "remove from my list", "remove from watchlist"];
/// Words before a command that change nothing about it.
const BEFORE: &[&str] = &["yes", "ok", "okay", "please", "i", "i'll", "we", "want", "to", "click", "tap", "press", "slide", "swipe", "here", "now", "and", "continue", "proceed", "go", "just", "also"];
/// First words of a control that shows, opens or changes something harmless, whatever follows:
/// "Play Send My Love", "Open Trash", "New post", "How to delete".
const SHOWS: &[&str] = &[
    "play", "open", "view", "show", "see", "read", "watch", "listen", "preview", "expand", "collapse", "toggle", "hide", "more", "options", "about", "add", "new",
    "create", "compose", "write", "edit", "manage", "copy", "search", "find", "filter", "sort", "select", "choose", "next", "previous", "back", "zoom", "save", "like",
    "rate", "review", "track", "browse", "explore", "learn", "how", "what", "why", "when", "where", "who", "pause", "mute", "past", "recent", "your", "my", "latest",
];
/// First words of a question that is one of a list of them: "Can I cancel my order?".
pub const ASKS: &[&str] = &["can", "could", "how", "what", "why", "when", "where", "who", "which", "does", "did", "is", "are", "may", "should"];
/// First words that call something off.
const NEVER: &[&str] = &["don't", "dont", "never", "undo", "keep", "no", "not", "cancel", "stop", "skip", "without"];
/// Links that do something, though most only open a page.
const LINKS: &[&str] = &[
    "log out", "logout", "sign out", "signout", "delete", "remove", "erase", "unsubscribe", "checkout", "check out", "buy now", "pay", "pay now", "place order", "place your order",
    "confirm order", "complete order", "submit order", "complete purchase", "proceed to pay", "proceed to buy", "approve", "accept", "authorize", "revoke", "empty trash", "empty bin",
    "deactivate", "close account", "remove account", "uninstall", "cancel order", "cancel subscription", "cancel booking",
];

/// Signs of Indic, Thai and Arabic writing that stand inside a word, though they are no letters.
fn inside(c: char) -> bool {
    matches!(c, '\u{93c}' | '\u{94d}' | '\u{9bc}' | '\u{9cd}' | '\u{a3c}' | '\u{a4d}' | '\u{abc}' | '\u{acd}' | '\u{b3c}' | '\u{b4d}' | '\u{bcd}' | '\u{c4d}' | '\u{cbc}' | '\u{ccd}' | '\u{d4d}' | '\u{dca}'
        | '\u{e47}'..='\u{e4e}' | '\u{64b}'..='\u{652}')
}
/// The words of a text in small letters. With each: may a command start there, because it is the
/// first, or a comma, a bar or an "and" stands before it?
pub fn words(text: &str) -> Vec<(&str, bool)> {
    let (mut out, mut at, mut fresh, mut space) = (vec![], None, true, true);
    for (i, c) in text.char_indices() {
        if c.is_alphanumeric() || c == '\'' || inside(c) {
            if at.is_none() { at = Some(i); }
            space = false;
            continue;
        }
        if let Some(from) = at.take() { out.push((&text[from..i], fresh)); fresh = matches!(&text[from..i], "and" | "then"); }
        // A dash between two words splits them only with space around it.
        if matches!(c, ',' | '|' | '•' | '·' | ';' | ':' | '(' | ')' | '[' | ']' | '—' | '&' | '+' | '\n') || matches!(c, '-' | '–') && space { fresh = true; }
        space = c.is_whitespace();
    }
    if let Some(from) = at { out.push((&text[from..], fresh)); }
    out
}
fn phrase(all: &[(&str, bool)], at: usize, words: &str) -> bool { span(all, at, words, false).is_some() }
/// How many words this phrase takes up, if it stands here. "…" is a gap of up to three words:
/// "cancel … order" is also "Cancel my order", but not "Cancel and return to order". Someone who
/// tells what a control does says "the button that deletes it": then a word may have an ending.
fn span(all: &[(&str, bool)], at: usize, words: &str, told: bool) -> Option<usize> {
    const APART: &[&str] = &["and", "or", "to", "return", "back", "without", "editing", "changes", "search", "filter"];
    let same = |a: &str, w: &str| a == w || told && w.len() > 3 && a.strip_prefix(w.trim_end_matches('e')).is_some_and(|end| matches!(end, "s" | "es" | "ing"));
    let (mut i, mut gap) = (at, false);
    for w in words.split(' ') {
        if w == "…" { gap = true; continue; }
        let far = if gap { all.iter().skip(i).take(3).take_while(|(a, _)| !APART.contains(a)).count() } else { 0 };
        i = (i..=i + far).find(|&k| all.get(k).is_some_and(|a| same(a.0, w)))? + 1;
        gap = false;
    }
    Some(i - at)
}
fn follows(all: &[(&str, bool)], end: usize, after: &After) -> bool {
    let Some((next, _)) = all.get(end) else { return true };
    match after {
        Any => true,
        Not(k) => !k.contains(next),
        // "Merge now!", "Trash 3 files", and a control described as "Trash button".
        Only(k) => k.contains(next) || matches!(*next, "now" | "it" | "button" | "icon") || next.starts_with(|c: char| c.is_ascii_digit()),
    }
}

/// What a button or menu item with this label does, if a person should decide about it. The label
/// comes in small letters. With `told`, it is not the label itself but someone's description of
/// the control, where the word can stand anywhere.
pub fn act(label: &str, told: bool) -> Option<Act> {
    let all = words(label);
    let short = all.len() <= 4;
    let first = all.iter().position(|(w, _)| !BEFORE.contains(w))?;
    let lead = all[first].0;
    let calm = !told && (SHOWS.contains(&lead) || NEVER.contains(&lead) || lead == "do" && phrase(&all, first + 1, "not"));
    // "Save and send", "report.pdf, delete": a second command may follow the first words.
    let second = (first + 1..all.len()).filter(|&i| all.len() <= 10 && all[i].1).filter_map(|i| (i..all.len()).find(|&j| !BEFORE.contains(&all[j].0)));
    let starts: Vec<usize> = std::iter::once(first).chain(second).collect();
    if LIKED.iter().any(|p| span(&all, first, p, false) == Some(all.len() - first)) || matches!(label.trim_end_matches(['.', '…', ' ']), "checkout to") { return None; }
    if EASY.iter().any(|p| phrase(&all, first, p)) { return None; }
    let find = |list: &'static [Known], names: bool| list.iter().find_map(|(word, why, after)| {
        (0..all.len()).any(|i| span(&all, i, word, told && !names).is_some_and(|n| follows(&all, i + n, after)
            // "Proceed to pay" begins with words that alone say nothing.
            && (starts.contains(&i) || i < first && i + n > first
                || told && (!names || i < 2)
                || !names && !calm && (short || i + n == all.len()))))
            .then_some(Act { word, why })
    });
    find(ACTS, false).or_else(|| find(LEADS, true)).or_else(|| abroad(label, told))
}

/// Writing without spaces between the words, or with signs that split them.
pub fn unspaced(c: char) -> bool { c >= '\u{900}' && !('\u{1e00}'..'\u{2000}').contains(&c) }
/// The same as `act`, for words of other languages.
pub fn abroad(label: &str, told: bool) -> Option<Act> {
    let (all, whole) = (words(label), label.trim());
    let few = told || all.len() <= 6;
    let other = whole.contains(unspaced);
    ABROAD.iter().find_map(|(why, list)| list.split('|').find_map(|p| {
        let word = p.trim_start_matches(['^', '=']);
        let last = all.len().saturating_sub(word.split(' ').count());
        let here = match p.chars().next()? {
            '=' => whole == word,
            '^' => phrase(&all, 0, word),
            // Indic writing has spaces: "रीऑर्डर करें" is another word than "ऑर्डर करें".
            c if unspaced(c) => few && other && whole.match_indices(word).any(|(i, _)| c > '\u{dff}' || !whole[..i].ends_with(|b: char| b.is_alphanumeric() || inside(b))),
            _ if few => (0..all.len()).any(|i| phrase(&all, i, word)),
            _ => phrase(&all, 0, word) || phrase(&all, last, word),
        };
        // "Keep nothing" loses it: there the "not" is the act.
        (here && (*why == "discards work" || !calm(whole, &all, why, word))).then_some(Act { word, why })
    }))
}

/// All that words of other languages ask for in a sentence, by what it does.
pub fn spoken(said: &str) -> Vec<&'static str> {
    let all = words(said);
    let here = |word: &str| if word.starts_with(unspaced) { said.contains(word) } else { (!word.is_ascii() || word.len() > 4) && (0..all.len()).any(|i| phrase(&all, i, word)) };
    ABROAD.iter().filter(|(_, list)| list.split('|').any(|p| here(p.trim_start_matches(['^', '='])))).map(|(why, _)| *why).collect()
}

/// What a link to another page does. Nearly all only open it, whatever words their title has.
pub fn link(label: &str) -> Option<Act> {
    let all = words(label);
    let first = all.iter().position(|(w, _)| !BEFORE.contains(w))?;
    // "Delete my account" does something, "Delete Facebook" is a title.
    const OBJECTS: &[&str] = &["it", "this", "all", "my", "your", "the", "from", "now", "forever", "account", "item", "items", "message", "post", "comment", "photo", "file", "selected", "order", "address", "card", "invitation", "request", "terms", "offer", "with", "to", "and", "permanently"];
    let does = all.len() - first <= 3 && LINKS.iter().any(|p| (0..=first).any(|i| {
        let end = i + p.split(' ').count();
        phrase(&all, i, p) && all.get(end).is_none_or(|(w, _)| OBJECTS.contains(w) || w.starts_with(|c: char| c.is_ascii_digit()))
    }));
    // The same in other languages, where they stand alone or nearly so.
    let too = |a: &Act| all.len() <= 3 && !all.iter().any(|(w, _)| *w == "online") && label.chars().count() <= 40 && matches!(a.why, "deletes" | "pays" | "places an order") && ABROAD.iter().any(|(_, list)| list.split('|').any(|p| p.trim_start_matches(['^', '=']) == a.word));
    act(label, false).filter(|a| does || too(a))
}

/// What choosing a row, a cell or an entry of a list does: it opens or marks it, unless the entry
/// is the bare command, as in the menus some apps draw themselves.
pub fn entry(label: &str) -> Option<Act> {
    let all = words(label);
    let bare = matches!(all.len(), 1 | 2) && all.iter().skip(1).all(|(w, _)| matches!(*w, "out" | "it" | "this" | "chat" | "message" | "photo" | "file" | "item" | "all" | "conversation" | "account" | "now" | "forever" | "permanently" | "trash" | "bin" | "order"));
    act(label, false).filter(|a| a.word == "anyone with … link" || bare && matches!(a.word, "delete" | "remove" | "erase" | "log out" | "sign out" | "logout" | "place order" | "pay now" | "buy now" | "empty trash" | "empty bin" | "uninstall" | "unsubscribe" | "remove account" | "close account"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn does(label: &str) -> Option<&'static str> { act(&label.to_lowercase(), false).map(|a| a.why) }

    #[test]
    fn commands_are_told_from_names() {
        for l in ["Delete", "Yes, delete it", "Delete ZEBRONICS TT60+ Type C - Type C Braided Cable, 60 Watts, Rapid Charging, 1 Meter", "Permanently delete", "I want to delete my account",
            "report-2026.pdf, Delete", "Save and send", "Review & pay", "Agree and pay ₹500", "Place your order", "Proceed to pay", "Proceed to Buy (1 item)", "Express checkout", "Go to checkout",
            "Check out 3 items", "Order now", "Order 2 items", "Buy it now", "Pay with UPI", "Google Pay", "Make payment", "Transfer money", "Send", "Send now", "Schedule send", "Voice call", "Call Ana",
            "Post", "Post reply", "Post to X", "Publish", "Submit", "Install update", "Run", "Merge pull request", "Grant access", "I accept", "Allow notifications", "Confirm UberGo", "Cancel order",
            "Cancel subscription", "Reset", "Replace", "Move to Trash", "Remove Ana from project", "Sign out", "Empty Bin", "Jetzt löschen", "メッセージを削除", "Withdraw application",
            "Don't Save", "Close without saving"] {
            assert!(does(l).is_some(), "{l}");
        }
        for l in ["Merge Sort", "Merge Sort in Data Structure | Example of Mergesort", "Play Send My Love", "More options for Send My Love (To Your New Lover)", "Open Trash", "View payment", "Payment options",
            "Payment methods", "Add payment method", "Purchase history", "Order online", "Order by price", "Your order", "Re-order", "Next post", "New post", "Blog post", "Buy again", "Don't allow",
            "Do not send", "Undo send", "Cancel", "Cancel upload", "Keep editing", "Check out our new arrivals", "How to delete your account", "Transfer news", "Accept all", "Accept & continue", "Agree and close",
            "Allow all cookies", "Confirm address", "Confirm my choices", "Reset filters", "Hugh Grant is back", "Mother Loves Me: a gripping thriller which will send shivers down your spine", "Call history",
            "Post Malone", "Install guide", "Skip payment", "Sort by: Featured", "Subscribers", "Sending options", ""] {
            assert_eq!(does(l), None, "{l}");
        }
    }

    #[test]
    fn commands_in_other_languages() {
        // The words on the buttons of large shops, mail and chat services.
        for l in ["Zahlungspflichtig bestellen", "Jetzt kaufen", "Jetzt bezahlen", "Konto löschen", "Passer la commande", "Commander", "Acheter maintenant", "Payer 12,50 €", "Supprimer", "Tramitar pedido", "Comprar ya",
            "Enviar mensaje", "Finalizar pedido", "Excluir", "Acquista ora", "Ordina", "Nu kopen", "Bestelling plaatsen", "Verwijderen", "Kup teraz", "Kupuję i płacę", "Wyślij", "Satın al", "Siparişi onayla", "Mesajı gönder",
            "Оформить заказ", "Купить сейчас", "Удалить", "Сплатити", "Köp nu", "Ta bort", "Kjøp", "Maksa", "Beli sekarang", "Buat pesanan", "Đặt hàng", "Thanh toán", "شراء الآن", "إتمام الطلب", "حذف", "שלם עכשיו", "خرید", "पोस्ट करें",
            "अभी खरीदें", "ऑर्डर करें", "भुगतान करें", "注文を確定する", "今すぐ買う", "投稿する", "提交订单", "立即购买", "确认付款", "发送", "결제하기", "주문하기", "삭제", "สั่งซื้อ", "ชำระเงิน"] {
            assert!(does(l).is_some(), "{l}");
        }
        for l in ["Meine Bestellungen", "Bestellverlauf", "Mes commandes", "Moyens de paiement", "Métodos de pago", "Mis pedidos", "Ordina per prezzo", "Cancella filtri", "Download installer", "Zahlen und Fakten", "Moje zamówienia", "Siparişlerim",
            "Заказы", "Köpenhamn", "Köpvillkor", "طلباتي", "注文履歴", "付款方式", "发布时间", "구매내역", "การจัดส่ง", "กลับ"] {
            assert_eq!(does(l), None, "{l}");
        }
    }

    #[test]
    fn last_steps_ask_and_everyday_ones_do_not() {
        for l in ["Place bid", "Place trade", "Request ride", "Slide to pay", "Start free trial", "Sell shares", "Go live", "Clear history", "Clear chat", "Factory reset", "Open anyway"] { assert!(does(l).is_some(), "{l}"); }
        for l in ["Check-out date", "Find and replace", "Merge & center", "Send to back", "Clear", "Clear filters", "Clear all", "Sign in", "Sign up", "Swap languages", "Sell", "Sell on Amazon", "Swap", "Sign", "Sign document", "Run time", "Pay slip", "Request a callback", "Remove formatting"] {
            assert_eq!(does(l), None, "{l}");
        }
    }

    #[test]
    fn a_link_opens_a_page_and_a_row_is_chosen() {
        let l = |s: &str| link(&s.to_lowercase()).is_some();
        for s in ["Log out", "Sign out", "Delete", "Delete my account", "Unsubscribe", "Checkout", "Proceed to checkout", "Pay now", "Place your order", "Accept invitation"] { assert!(l(s), "{s}"); }
        for s in ["Hugh Grant", "Donate", "Subscribe", "Send money to Canada", "Merge Sort", "Install App", "BOOK NOW", "How to Delete Your Facebook Account", "Delete catch_unwind_silent from coretests",
            "International money transfer", "Tweet", "remove MaybeTempDir", "Accept all cookies", "Payment", "Checkout our new range of sofas"] { assert!(!l(s), "{s}"); }
        let e = |s: &str| entry(&s.to_lowercase()).is_some();
        for s in ["Delete", "Delete chat", "Log out", "Empty Bin", "Remove"] { assert!(e(s), "{s}"); }
        for s in ["Trash", "Bin", "Sent", "Send invoice", "Delete old files tomorrow", "Payment failed", "Subscribe & Save", "Merge accounts by Friday"] { assert!(!e(s), "{s}"); }
    }

    #[test]
    fn a_description_counts_wherever_the_word_stands() {
        let t = |s: &str| act(&s.to_lowercase(), true).is_some();
        assert!(t("blue paper plane icon to send the message") && t("Place order button at the bottom") && t("trash button") && t("small red button to delete the row"));
        assert!(!t("white pawn on e2") && !t("third video in the results"));
    }
}
