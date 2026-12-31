//! Labs › TinyASR strings: the Labs card, the picker's line, and the notice
//! shown while a saved choice can't run.
//!
//! Not yet reviewed by native speakers, like their neighbouring tables.

/// Columns: Polish, Chinese (Simplified), Japanese, German, Spanish, Ukrainian.
#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("TinyASR", ["TinyASR", "TinyASR", "TinyASR", "TinyASR", "TinyASR", "TinyASR"]),
    ("Offer TinyASR, a very small model from Telegram for English, Spanish, Italian, and Portuguese, in the speech model list", ["Oferuj TinyASR, bardzo mały model od Telegrama dla angielskiego, hiszpańskiego, włoskiego i portugalskiego, na liście modeli mowy", "在语音模型列表中提供 TinyASR，这是 Telegram 推出的超小模型，支持英语、西班牙语、意大利语和葡萄牙语", "音声モデルの一覧に、英語、スペイン語、イタリア語、ポルトガル語に対応した Telegram の非常に小さなモデル、TinyASR を追加します", "TinyASR, ein sehr kleines Modell von Telegram für Englisch, Spanisch, Italienisch und Portugiesisch, in der Sprachmodell-Liste anbieten", "Ofrece TinyASR, un modelo muy pequeño de Telegram para inglés, español, italiano y portugués, en la lista de modelos de voz", "Пропонуйте TinyASR, дуже малу модель від Telegram для англійської, іспанської, італійської та португальської, у списку мовних моделей"]),
    ("A tiny download for English, Spanish, Italian, and Portuguese", ["Bardzo mały plik do pobrania dla angielskiego, hiszpańskiego, włoskiego i portugalskiego", "下载极小，支持英语、西班牙语、意大利语和葡萄牙语", "英語、スペイン語、イタリア語、ポルトガル語向けのごく小さなダウンロード", "Ein winziger Download für Englisch, Spanisch, Italienisch und Portugiesisch", "Una descarga mínima para inglés, español, italiano y portugués", "Крихітне завантаження для англійської, іспанської, італійської та португальської"]),
    ("{model} needs Labs › TinyASR, so Hex uses {fallback} until you turn it on or choose another model", ["{model} wymaga Laboratorium › TinyASR, więc Hex używa {fallback}, dopóki go nie włączysz albo nie wybierzesz innego modelu", "{model} 需要开启实验室 › TinyASR，因此在你开启它或选择其他模型之前，Hex 将使用 {fallback}", "{model} にはラボ › TinyASR が必要なため、オンにするか別のモデルを選ぶまで Hex は {fallback} を使います", "{model} braucht Labs › TinyASR, daher verwendet Hex {fallback}, bis du es aktivierst oder ein anderes Modell wählst", "{model} necesita Labs › TinyASR, así que Hex usa {fallback} hasta que lo actives o elijas otro modelo", "{model} потребує Лабораторія › TinyASR, тож Hex використовує {fallback}, доки ви її не увімкнете або не виберете іншу модель"]),
];

#[rustfmt::skip]
pub(super) const FRENCH: &[(&str, &str)] = &[
    ("TinyASR", "TinyASR"),
    ("Offer TinyASR, a very small model from Telegram for English, Spanish, Italian, and Portuguese, in the speech model list", "Propose TinyASR, un très petit modèle de Telegram pour l'anglais, l'espagnol, l'italien et le portugais, dans la liste des modèles vocaux"),
    ("A tiny download for English, Spanish, Italian, and Portuguese", "Un tout petit téléchargement pour l'anglais, l'espagnol, l'italien et le portugais"),
    ("{model} needs Labs › TinyASR, so Hex uses {fallback} until you turn it on or choose another model", "{model} nécessite Labs › TinyASR, Hex utilise donc {fallback} jusqu'à ce que vous l'activiez ou choisissiez un autre modèle"),
];

#[rustfmt::skip]
pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    ("TinyASR", "TinyASR"),
    ("Offer TinyASR, a very small model from Telegram for English, Spanish, Italian, and Portuguese, in the speech model list", "Oferece o TinyASR, um modelo muito pequeno do Telegram para inglês, espanhol, italiano e português, na lista de modelos de voz"),
    ("A tiny download for English, Spanish, Italian, and Portuguese", "Um download minúsculo para inglês, espanhol, italiano e português"),
    ("{model} needs Labs › TinyASR, so Hex uses {fallback} until you turn it on or choose another model", "{model} precisa de Labs › TinyASR, então o Hex usa {fallback} até você ativá-lo ou escolher outro modelo"),
];

#[rustfmt::skip]
pub(super) const RUSSIAN: &[(&str, &str)] = &[
    ("TinyASR", "TinyASR"),
    ("Offer TinyASR, a very small model from Telegram for English, Spanish, Italian, and Portuguese, in the speech model list", "Предлагайте TinyASR, очень маленькую модель от Telegram для английского, испанского, итальянского и португальского, в списке моделей речи"),
    ("A tiny download for English, Spanish, Italian, and Portuguese", "Крошечная загрузка для английского, испанского, итальянского и португальского"),
    ("{model} needs Labs › TinyASR, so Hex uses {fallback} until you turn it on or choose another model", "{model} требует Лаборатория › TinyASR, поэтому Hex использует {fallback}, пока вы её не включите или не выберете другую модель"),
];

#[rustfmt::skip]
pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    ("TinyASR", "TinyASR"),
    ("Offer TinyASR, a very small model from Telegram for English, Spanish, Italian, and Portuguese, in the speech model list", "A TinyASR, a Telegram angol, spanyol, olasz és portugál nyelvű, nagyon kicsi modelljének felajánlása a beszédmodell-listában"),
    ("A tiny download for English, Spanish, Italian, and Portuguese", "Apró letöltés angol, spanyol, olasz és portugál nyelvhez"),
    ("{model} needs Labs › TinyASR, so Hex uses {fallback} until you turn it on or choose another model", "{model} a Labor › TinyASR lehetőséget igényli, ezért a Hex a(z) {fallback} modellt használja, amíg be nem kapcsolja, vagy nem választ másik modellt"),
];

#[rustfmt::skip]
pub(super) const TURKISH: &[(&str, &str)] = &[
    ("TinyASR", "TinyASR"),
    ("Offer TinyASR, a very small model from Telegram for English, Spanish, Italian, and Portuguese, in the speech model list", "Konuşma modeli listesinde Telegram'ın İngilizce, İspanyolca, İtalyanca ve Portekizce için çok küçük modeli TinyASR'ı sunun"),
    ("A tiny download for English, Spanish, Italian, and Portuguese", "İngilizce, İspanyolca, İtalyanca ve Portekizce için çok küçük bir indirme"),
    ("{model} needs Labs › TinyASR, so Hex uses {fallback} until you turn it on or choose another model", "{model} için Labs › TinyASR gerekli; bu nedenle bunu açana veya başka bir model seçene kadar Hex {fallback} kullanır"),
];

#[rustfmt::skip]
pub(super) const ITALIAN: &[(&str, &str)] = &[
    ("TinyASR", "TinyASR"),
    ("Offer TinyASR, a very small model from Telegram for English, Spanish, Italian, and Portuguese, in the speech model list", "Offri TinyASR, un modello molto piccolo di Telegram per inglese, spagnolo, italiano e portoghese, nell'elenco dei modelli vocali"),
    ("A tiny download for English, Spanish, Italian, and Portuguese", "Un download minuscolo per inglese, spagnolo, italiano e portoghese"),
    ("{model} needs Labs › TinyASR, so Hex uses {fallback} until you turn it on or choose another model", "{model} richiede Labs › TinyASR, quindi Hex usa {fallback} finché non lo attivi o scegli un altro modello"),
];

#[rustfmt::skip]
pub(super) const DUTCH: &[(&str, &str)] = &[
    ("TinyASR", "TinyASR"),
    ("Offer TinyASR, a very small model from Telegram for English, Spanish, Italian, and Portuguese, in the speech model list", "Bied TinyASR, een heel klein model van Telegram voor Engels, Spaans, Italiaans en Portugees, aan in de lijst met spraakmodellen"),
    ("A tiny download for English, Spanish, Italian, and Portuguese", "Een piepkleine download voor Engels, Spaans, Italiaans en Portugees"),
    ("{model} needs Labs › TinyASR, so Hex uses {fallback} until you turn it on or choose another model", "{model} vereist Labs › TinyASR, dus Hex gebruikt {fallback} totdat je dit aanzet of een ander model kiest"),
];
