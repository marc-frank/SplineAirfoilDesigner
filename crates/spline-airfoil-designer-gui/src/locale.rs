//! The decimal sign the app writes: the system's.

/// Languages that write a decimal comma, but in the regions of
/// [`POINT_REGIONS`]. The three lists are those of the Unicode CLDR
/// (version 48) for numbers in Latin digits, the only ones the app writes.
const COMMA_LANGUAGES: &[&str] = &[
    "af", "agq", "ast", "az", "bas", "be", "bg", "blo", "br", "bs", "bua", "ca", "cs", "cv", "da", "de", "dsb", "dua", "dyo", "el", "eo", "es", "et",
    "eu", "ewo", "ff", "fi", "fo", "fr", "fur", "fy", "gl", "hr", "hsb", "hu", "hy", "ia", "id", "ie", "is", "it", "jgo", "jv", "ka", "kab", "kea",
    "kgp", "kk", "kkj", "kl", "ksf", "ksh", "ku", "ky", "lb", "lij", "lmo", "ln", "lo", "lt", "lu", "lv", "mgh", "mk", "mua", "nb", "nds", "nl",
    "nmg", "nn", "nnh", "no", "oc", "os", "pl", "pms", "prg", "ps", "pt", "rm", "rn", "ro", "ru", "rw", "sah", "sc", "scn", "se", "seh", "sg", "shi",
    "sk", "sl", "smn", "sq", "sr", "su", "sv", "szl", "tg", "tk", "tok", "tr", "tt", "tzm", "uk", "uz", "vec", "vi", "vmw", "wae", "wo", "yav", "yrl",
    "zgh",
];

/// Regions that write a decimal point although their language writes a
/// comma: German and Italian in Switzerland, German in Liechtenstein,
/// Spanish in Mexico, the United States, Central America, the Caribbean,
/// Peru, Brazil and Latin America as a whole (`es-419`), Kazakh in China
/// and Kurdish in Iraq.
const POINT_REGIONS: &[&str] = &[
    "de-ch", "de-li", "es-419", "es-br", "es-bz", "es-cu", "es-do", "es-gt", "es-hn", "es-mx", "es-ni", "es-pa", "es-pe", "es-pr", "es-sv", "es-us",
    "it-ch", "kk-cn", "ku-iq",
];

/// Regions that write a decimal comma although their language writes a
/// point: English in South Africa, Indonesia, Georgia, Ukraine, Norway and
/// twenty countries of the European Union (Germany, France, Poland and
/// more), Arabic in Algeria, Lebanon, Libya, Morocco, Mauritania and
/// Tunisia, Malay in Brunei and Indonesia, Quechua in Bolivia, Swahili in
/// the Democratic Republic of the Congo.
const COMMA_REGIONS: &[&str] = &[
    "ar-dz", "ar-lb", "ar-ly", "ar-ma", "ar-mr", "ar-tn", "en-at", "en-be", "en-cz", "en-de", "en-dk", "en-ee", "en-es", "en-fi", "en-fr", "en-ge",
    "en-hu", "en-id", "en-it", "en-lt", "en-lv", "en-nl", "en-no", "en-pl", "en-pt", "en-ro", "en-se", "en-si", "en-sk", "en-ua", "en-za", "ms-bn",
    "ms-id", "qu-bo", "sw-cd",
];

/// `,` where the system writes a decimal comma, else `.` ([`system_point`]).
/// Under test `.`, whatever the machine's locale: the tests run side by
/// side in one process, and each window they make sets the decimal point
/// for all of them, also while another test reads its numbers.
pub fn decimal_point() -> char {
    if cfg!(test) {
        return '.';
    }
    system_point()
}

/// The decimal sign of the system's number format, `,` or `.` (the app
/// writes one of the two; any other sign is taken as `.`): the one the
/// system names ([`system_sign`]), else the one of the locale's language
/// and region ([`point_of`] of [`locale`]).
fn system_point() -> char {
    match system_sign() {
        Some(sign) => point_from(&sign),
        None => point_of(&locale()),
    }
}

/// `,` for a decimal sign that is a comma, else `.`.
fn point_from(sign: &str) -> char {
    if sign.trim() == "," {
        ','
    } else {
        '.'
    }
}

/// The decimal sign of the user's regional format (`GetLocaleInfoEx` with
/// `LOCALE_SDECIMAL`), which Windows sets apart from the display language;
/// none where Windows gives none.
#[cfg(windows)]
fn system_sign() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocaleInfoEx(locale: *const u16, kind: u32, data: *mut u16, length: i32) -> i32;
    }
    // LOCALE_SDECIMAL; no locale name is the user's (LOCALE_NAME_USER_DEFAULT).
    const DECIMAL: u32 = 0x0E;
    // At most four characters with the closing null, says Windows.
    let mut buffer = [0u16; 8];
    // SAFETY: the buffer is as long as the call is told.
    let written = unsafe { GetLocaleInfoEx(std::ptr::null(), DECIMAL, buffer.as_mut_ptr(), buffer.len() as i32) };
    // The count includes the closing null.
    (written > 1).then(|| String::from_utf16_lossy(&buffer[..written as usize - 1]))
}

/// The decimal sign the browser writes numbers with (`Intl.NumberFormat`).
#[cfg(target_arch = "wasm32")]
fn system_sign() -> Option<String> {
    crate::web::decimal_sign()
}

/// macOS, Linux and the other systems name no sign here: the locale's
/// language and region tell it.
#[cfg(not(any(windows, target_arch = "wasm32")))]
fn system_sign() -> Option<String> {
    None
}

/// The locale the app writes numbers like where the system names no
/// decimal sign of its own: on Linux and the other Unix systems but macOS
/// the one the C library takes for numbers (`LC_ALL`, else `LC_NUMERIC`,
/// else `LANG`), otherwise the system's language.
#[cfg(not(target_arch = "wasm32"))]
fn locale() -> String {
    #[cfg(all(unix, not(target_os = "macos")))]
    for name in ["LC_ALL", "LC_NUMERIC", "LANG"] {
        if let Some(locale) = std::env::var(name).ok().filter(|v| !v.is_empty()) {
            return locale;
        }
    }
    sys_locale::get_locale().unwrap_or_default()
}

/// The browser's language.
#[cfg(target_arch = "wasm32")]
fn locale() -> String {
    crate::web::language()
}

/// The decimal sign of a locale (`de-CH`, `es_MX.UTF-8`, `sr-Latn-RS`,
/// `es-419`): its region's where the region writes another than its
/// language, else its language's.
fn point_of(locale: &str) -> char {
    let locale = locale.to_lowercase();
    let mut tags = locale.split(['-', '_', '.', '@']);
    let language = tags.next().unwrap_or("");
    // The region: two letters, or three digits; a script (`latn`) or a
    // character set (`utf-8`) is none.
    let region = tags.find(|t| (t.len() == 2 && t.bytes().all(|b| b.is_ascii_alphabetic())) || (t.len() == 3 && t.bytes().all(|b| b.is_ascii_digit())));
    let tag = region.map(|r| format!("{language}-{r}"));
    let comma = match tag.as_deref() {
        Some(t) if POINT_REGIONS.contains(&t) => false,
        Some(t) if COMMA_REGIONS.contains(&t) => true,
        _ => COMMA_LANGUAGES.contains(&language),
    };
    if comma {
        ','
    } else {
        '.'
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A locale's decimal sign is its region's where the region writes
    /// another than its language: Mexico writes a point, Spain a comma;
    /// Icelandic, Albanian and Macedonian write a comma, as do Armenian,
    /// Lao, Greenlandic, Northern Sami, the Sorbian languages and
    /// Asturian, and Khmer a point, as the Unicode CLDR 48 writes them
    /// (review finding 58).
    #[test]
    fn a_locale_writes_its_region_s_decimal_sign() {
        let comma = [
            "de-DE", "de_AT.UTF-8", "es-ES", "es_AR.UTF-8", "fr-CH", "is-IS", "sq", "mk-MK", "sr-Latn-RS", "en-DE", "en_ZA.UTF-8", "pt-BR", "ru", "hy-AM", "lo-LA", "kl-GL",
            "se_NO.UTF-8", "dsb-DE", "hsb_DE.UTF-8", "ast_ES.UTF-8", "ku-TR", "en-PL", "ar-MA", "qu-BO",
        ];
        let point = [
            "en-US", "en_GB.UTF-8", "de-CH", "de_LI", "it-CH", "es-MX", "es_US.UTF-8", "es-419", "ja-JP", "zh-Hans-CN", "C.UTF-8", "POSIX", "", "km_KH.UTF-8", "kk-CN",
            "ku-IQ", "ar-EG", "en-CH",
        ];
        for locale in comma {
            assert_eq!(point_of(locale), ',', "{locale}");
        }
        for locale in point {
            assert_eq!(point_of(locale), '.', "{locale}");
        }
        assert_eq!(point_from(","), ',');
        assert_eq!(point_from("."), '.');
        assert_eq!(point_from("\u{066B}"), '.', "a sign the app does not write");
    }

    /// Windows names the decimal sign of the user's regional format.
    #[cfg(windows)]
    #[test]
    fn windows_names_the_regional_decimal_sign() {
        let sign = system_sign().expect("a decimal sign");
        assert!(!sign.is_empty() && sign.chars().count() <= 3, "{sign:?}");
    }
}
