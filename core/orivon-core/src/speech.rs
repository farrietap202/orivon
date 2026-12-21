//! Text for the voice: what is written on screen is not always what must be said. Speech engines
//! stumble on figures ("1.200 €", "3,5 %"), acronyms ("IA", "GPT") and English names ("Google",
//! "WhatsApp"), which is why some words could not be understood. `speakable` writes them the way
//! they sound in Spanish; captions keep the original spelling.

const UNITS: [&str; 30] = [
    "cero", "uno", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce", "trece", "catorce", "quince", "dieciséis", "diecisiete", "dieciocho",
    "diecinueve", "veinte", "veintiuno", "veintidós", "veintitrés", "veinticuatro", "veinticinco", "veintiséis", "veintisiete", "veintiocho", "veintinueve",
];
const TENS: [&str; 10] = ["", "", "", "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"];
const HUNDREDS: [&str; 10] = ["", "ciento", "doscientos", "trescientos", "cuatrocientos", "quinientos", "seiscientos", "setecientos", "ochocientos", "novecientos"];

/// Cardinal number in Spanish words (up to billions of the long scale).
pub fn number_words(n: u64) -> String {
    match n {
        0..=29 => UNITS[n as usize].into(),
        30..=99 => {
            let (t, u) = (n / 10, n % 10);
            if u == 0 { TENS[t as usize].into() } else { format!("{} y {}", TENS[t as usize], UNITS[u as usize]) }
        }
        100 => "cien".into(),
        101..=999 => join(HUNDREDS[(n / 100) as usize].into(), n % 100),
        1_000..=999_999 => {
            let k = n / 1000;
            join(if k == 1 { "mil".into() } else { format!("{} mil", apocope(&number_words(k))) }, n % 1000)
        }
        1_000_000..=999_999_999_999 => {
            let m = n / 1_000_000;
            join(if m == 1 { "un millón".into() } else { format!("{} millones", apocope(&number_words(m))) }, n % 1_000_000)
        }
        _ => n.to_string().chars().map(|c| UNITS[c.to_digit(10).unwrap_or(0) as usize]).collect::<Vec<_>>().join(" "),
    }
}

fn join(head: String, rest: u64) -> String {
    if rest == 0 { head } else { format!("{head} {}", number_words(rest)) }
}

/// "veintiuno mil" -> "veintiún mil", "treinta y uno" -> "treinta y un" before a noun.
fn apocope(s: &str) -> String {
    if let Some(p) = s.strip_suffix("veintiuno") {
        format!("{p}veintiún")
    } else if let Some(p) = s.strip_suffix("uno") {
        format!("{p}un")
    } else {
        s.into()
    }
}

/// How each word is said in Spanish (lower-case key).
const SAY: &[(&str, &str)] = &[
    ("ia", "i a"), ("ai", "ei ai"), ("api", "api"), ("chatgpt", "chat ge pe te"), ("gpt", "ge pe te"), ("claude", "clod"), ("openai", "open ei ai"), ("gemini", "yéminai"),
    ("copilot", "copáilot"), ("google", "gúguel"), ("youtube", "yutub"), ("tiktok", "tic toc"), ("whatsapp", "guátsap"), ("facebook", "féisbuc"), ("gmail", "yimeil"), ("email", "imeil"),
    ("emails", "imeils"), ("e-mail", "imeil"), ("iphone", "áifon"), ("apple", "ápol"), ("microsoft", "máicrosoft"), ("windows", "güíndous"), ("python", "páiton"), ("github", "guítjab"),
    ("software", "sófgüer"), ("hardware", "járgüer"), ("online", "onláin"), ("offline", "ofláin"), ("marketing", "márquetin"), ("streaming", "estrímin"), ("netflix", "nétflix"),
    ("spotify", "espótifai"), ("reel", "ril"), ("reels", "rils"), ("shorts", "shorts"), ("like", "laik"), ("likes", "laiks"), ("feedback", "fídbac"), ("smartphone", "esmárfon"), ("wifi", "güífi"),
    ("wi-fi", "güífi"), ("bluetooth", "blútuz"), ("cashback", "cásbac"), ("freelance", "frílans"), ("freelancer", "frílancer"), ("uber", "úber"), ("scroll", "escrol"), ("spam", "espam"),
    ("deepfake", "dip féic"), ("deepfakes", "dip féics"), ("hacker", "jáquer"), ("hackers", "jáquers"), ("zoom", "zum"), ("trading", "tréidin"), ("coach", "couch"), ("burnout", "bérnaut"),
    ("notebook", "nóutbuc"), ("notebooklm", "nóutbuc ele eme"), ("excel", "excel"), ("powerpoint", "páuerpoint"), ("outlook", "áutluc"), ("photoshop", "fotoshop"), ("startup", "estártap"),
    ("startups", "estártaps"), ("influencer", "influéncer"), ("chatbot", "chatbot"), ("nvidia", "envidia"), ("tesla", "tesla"), ("ok", "okéi"), ("black", "blac"), ("friday", "fráidei"),
    ("gaming", "guéimin"), ("gamer", "guéimer"), ("site", "sait"), ("web", "güeb"), ("workflow", "güórcflou"), ("playwright", "pléirait"), ("cursor", "cursor"), ("slack", "eslac"),
    ("stress", "estrés"), ("smart", "esmart"), ("tv", "te ve"), ("eeuu", "estados unidos"), ("ee.uu", "estados unidos"), ("etc", "etcétera"), ("vs", "contra"), ("dr", "doctor"), ("dra", "doctora"),
    ("sr", "señor"), ("sra", "señora"), ("km", "kilómetros"), ("kg", "kilos"), ("cm", "centímetros"), ("mb", "megas"), ("gb", "gigas"), ("min", "minutos"),
];

const LETTERS: &[(char, &str)] = &[
    ('b', "be"), ('c', "ce"), ('d', "de"), ('f', "efe"), ('g', "ge"), ('h', "hache"), ('j', "jota"), ('k', "ka"), ('l', "ele"), ('m', "eme"), ('n', "ene"), ('p', "pe"), ('q', "cu"), ('r', "erre"),
    ('s', "ese"), ('t', "te"), ('v', "uve"), ('w', "doble uve"), ('x', "equis"), ('y', "i griega"), ('z', "zeta"), ('a', "a"), ('e', "e"), ('i', "i"), ('o', "o"), ('u', "u"), ('ñ', "eñe"),
];

fn spell(w: &str) -> String {
    w.to_lowercase().chars().filter_map(|c| LETTERS.iter().find(|(l, _)| *l == c).map(|(_, n)| *n)).collect::<Vec<_>>().join(" ")
}

/// Reads "1.200", "3,5", "2026", "50" with an optional unit; None if it is not a figure.
fn figure(tok: &str) -> Option<String> {
    let mut t = tok.trim();
    let mut before = String::new();
    let mut unit = "";
    if let Some(r) = t.strip_prefix(['$', '€']) {
        unit = if t.starts_with('$') { "dólares" } else { "euros" };
        t = r;
    } else if let Some(r) = t.strip_prefix('+') {
        before = "más de ".into();
        t = r;
    } else if let Some(r) = t.strip_prefix('#') {
        before = "número ".into();
        t = r;
    }
    for (suffix, name) in [("%", "por ciento"), ("€", "euros"), ("$", "dólares"), ("º", "grados"), ("°", "grados"), ("x", "veces"), ("h", "horas"), ("s", "segundos"), ("K", "mil"), ("k", "mil"), ("M", "millones")] {
        if let Some(r) = t.strip_suffix(suffix) {
            if r.ends_with(|c: char| c.is_ascii_digit()) {
                t = r;
                unit = name;
                break;
            }
        }
    }
    if t.is_empty() || !t.starts_with(|c: char| c.is_ascii_digit()) || !t.ends_with(|c: char| c.is_ascii_digit()) || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',' || c == ':') {
        return None;
    }
    let num = |s: &str| s.parse::<u64>().ok();
    let words = if let Some((h, m)) = t.split_once(':') {
        let (h, m) = (num(h)?, num(m)?);
        if m == 0 { format!("{} en punto", number_words(h)) } else { format!("{} y {}", number_words(h), number_words(m)) }
    } else {
        // "1.200" / "1,200" are thousands; "3,5" / "3.5" decimals
        let groups: Vec<&str> = t.split(['.', ',']).collect();
        if groups.len() > 1 && groups[1..].iter().all(|g| g.len() == 3) && groups[0] != "0" {
            number_words(num(&groups.concat())?)
        } else if groups.len() == 2 {
            let dec = groups[1];
            let zeros = dec.chars().take_while(|c| *c == '0').count();
            let tail = dec.trim_start_matches('0');
            let mut d = vec!["cero"; zeros].join(" ");
            if !tail.is_empty() {
                d = format!("{d} {}", number_words(num(tail)?));
            }
            format!("{} coma {}", number_words(num(groups[0])?), d.trim())
        } else if groups.len() == 1 {
            number_words(num(t)?)
        } else {
            return None;
        }
    };
    let one = words == "uno";
    Some(match unit {
        "" => format!("{before}{words}"),
        u if one => format!("{before}{} {}", if u == "horas" { "una" } else { "un" }, match u { "euros" => "euro", "dólares" => "dólar", "horas" => "hora", "segundos" => "segundo", "grados" => "grado", "veces" => "vez", o => o }),
        "por ciento" => format!("{before}{words} por ciento"),
        u => format!("{before}{} {u}", apocope(&words)),
    })
}

/// The narration as it must be pronounced.
pub fn speakable(text: &str, lang: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| match c {
            '\r' | '\n' | '\t' | '_' | '*' | '/' | '\\' | '|' => ' ',
            '—' | '–' => ',',
            '«' | '»' | '"' | '“' | '”' | '(' | ')' | '[' | ']' => ' ',
            '…' => '.',
            c => c,
        })
        // emoji and symbols the engines read aloud or choke on
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || ".,;:¿?¡!%€$+#º°'-&@".contains(*c))
        .collect();
    if !lang.starts_with("es") {
        return clean.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let mut out: Vec<String> = Vec::new();
    let toks: Vec<&str> = clean.split_whitespace().collect();
    let mut i = 0;
    while i < toks.len() {
        let raw = toks[i];
        let head: String = raw.chars().take_while(|c| "¿¡'".contains(*c)).collect();
        let body = &raw[head.len()..];
        let core = body.trim_end_matches(['.', ',', ';', ':', '?', '!', '\'']);
        let tail = &body[core.len()..];
        let mut word = core.to_string();
        // "3 %" and "20 €" written with a space
        let glued = toks.get(i + 1).and_then(|n| {
            let sign = n.trim_end_matches(['.', ',', ';', ':', '?', '!']);
            (["%", "€", "$"].contains(&sign) && tail.is_empty()).then(|| (format!("{core}{sign}"), n[sign.len()..].to_string()))
        });
        let mut tail = tail.to_string();
        if let Some((joined, t)) = glued.filter(|(j, _)| figure(j).is_some()) {
            word = figure(&joined).unwrap();
            tail = t;
            i += 1;
        } else if let Some(f) = figure(core) {
            // "21 euros" -> "veintiún euros"
            word = if toks.get(i + 1).map(|n| n.starts_with(|c: char| c.is_alphabetic())).unwrap_or(false) && tail.is_empty() && !["y", "de", "a", "o", "por", "en", "al", "es"].contains(&toks[i + 1]) {
                let fem = toks[i + 1].trim_end_matches(['.', ',', '?', '!']).ends_with("as");
                if f == "uno" && fem { "una".into() } else { apocope(&f) }
            } else {
                f
            };
        } else if core == "&" {
            word = "y".into();
        } else {
            let low = core.to_lowercase();
            let letters = core.chars().filter(|c| c.is_alphabetic()).count();
            let caps = letters >= 2 && core.chars().all(|c| !c.is_lowercase());
            let vowels = low.chars().filter(|c| "aeiouáéíóú".contains(*c)).count();
            // "IA" is the acronym, "ia" inside a normal word never gets here
            if let Some((_, say)) = SAY.iter().find(|(k, _)| *k == low).filter(|(k, _)| *k != "min" && *k != "ai" || caps || out.last().map(|p| p.ends_with(|c: char| c.is_alphabetic())).unwrap_or(false) && *k == "min") {
                word = say.to_string();
            } else if caps && vowels == 0 && letters <= 5 {
                word = spell(core);
            } else if caps {
                // engines spell out or shout words in capitals
                word = low;
            }
        }
        out.push(format!("{head}{word}{tail}"));
        i += 1;
    }
    let mut s = out.join(" ").replace(" ,", ",").replace(",,", ",").replace(" .", ".");
    // a closing mark gives the last word its falling tone instead of cutting it
    if !s.ends_with(['.', '?', '!']) {
        s = format!("{}.", s.trim_end_matches([',', ';', ':', ' ']));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_in_spanish() {
        assert_eq!(number_words(21), "veintiuno");
        assert_eq!(number_words(1200), "mil doscientos");
        assert_eq!(number_words(21_000), "veintiún mil");
        assert_eq!(number_words(2_350_101), "dos millones trescientos cincuenta mil ciento uno");
    }

    #[test]
    fn figures_acronyms_and_english_become_sayable() {
        assert_eq!(speakable("Pierdes 1.200 € al año", "es"), "Pierdes mil doscientos euros al año.");
        assert_eq!(speakable("El 73 % paga $1", "es"), "El setenta y tres por ciento paga un dólar.");
        assert_eq!(speakable("¿Usas IA o ChatGPT?", "es"), "¿Usas i a o chat ge pe te?");
        assert_eq!(speakable("Comenta ATAJOS y descarga el PDF", "es"), "Comenta atajos y descarga el pe de efe.");
        assert_eq!(speakable("Sube 3,5% en 21 días", "es"), "Sube tres coma cinco por ciento en veintiún días.");
        assert_eq!(speakable("Son 31 horas 🔥 — imposible", "es"), "Son treinta y un horas , imposible.".replace(" ,", ","));
        assert_eq!(speakable("Abre Google.", "es"), "Abre gúguel.");
    }
}
