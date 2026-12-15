use super::types::*;

pub(crate) fn contains_legacy(text: &str) -> bool {
    text.contains(LEGACY_PROJECT)
        || text.contains(LEGACY_CRATE)
        || text.contains(LEGACY_LANGUAGE_VERSION)
        || text.contains("Velvet-Ballastics")
        || text.contains("VELVET-BALLASTICS")
        || text.contains("velvet‐ballistics")
}

pub(crate) fn class_for_text(text: &str) -> OccurrenceClass {
    if text.contains(LEGACY_CRATE) {
        OccurrenceClass::InvalidLegacy {
            spelling_class: SpellingClass::LegacyCrateModuleSpelling,
            remediation: CANONICAL_UNDERSCORE.to_owned(),
        }
    } else if text.contains(LEGACY_LANGUAGE_VERSION) {
        OccurrenceClass::InvalidLegacy {
            spelling_class: SpellingClass::LegacyLanguageVersionSpelling,
            remediation: CANONICAL_LANGUAGE_VERSION.to_owned(),
        }
    } else {
        OccurrenceClass::InvalidLegacy {
            spelling_class: SpellingClass::LegacyProjectSpelling,
            remediation: CANONICAL_HYPHEN.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_legacy_returns_true_for_legacy_project() {
        assert!(contains_legacy(LEGACY_PROJECT));
    }

    #[test]
    fn contains_legacy_returns_true_for_legacy_crate() {
        assert!(contains_legacy(concat!("velvet_", "ballastics", " crate")));
    }

    #[test]
    fn contains_legacy_returns_true_for_legacy_language_version() {
        assert!(contains_legacy(LEGACY_LANGUAGE_VERSION));
    }

    #[test]
    fn contains_legacy_returns_true_for_pascal_case_legacy() {
        assert!(contains_legacy("Velvet-Ballastics rule"));
    }

    #[test]
    fn contains_legacy_returns_true_for_uppercase_legacy() {
        assert!(contains_legacy("VELVET-BALLASTICS"));
    }

    #[test]
    fn contains_legacy_returns_false_for_clean_text() {
        assert!(!contains_legacy("this is clean"));
    }

    #[test]
    fn contains_legacy_returns_false_for_canonical_hyphen() {
        assert!(!contains_legacy("velvet-ballistics"));
    }

    #[test]
    fn contains_legacy_returns_false_for_canonical_underscore() {
        assert!(!contains_legacy("velvet_ballistics"));
    }

    #[test]
    fn class_for_text_returns_legacy_crate_module_spelling()
    -> Result<(), Box<dyn std::error::Error>> {
        let result = class_for_text(concat!("velvet_", "ballastics", " is wrong"));
        match result {
            OccurrenceClass::InvalidLegacy {
                spelling_class,
                remediation,
            } => {
                check_assert_eq!(spelling_class, SpellingClass::LegacyCrateModuleSpelling);
                check_assert_eq!(remediation, CANONICAL_UNDERSCORE);
            }
            _ => return Err("wrong occurrence class".into()),
        }
        Ok(())
    }

    #[test]
    fn class_for_text_returns_legacy_language_version_spelling()
    -> Result<(), Box<dyn std::error::Error>> {
        let text = format!("use {LEGACY_LANGUAGE_VERSION} here");
        let result = class_for_text(&text);
        match result {
            OccurrenceClass::InvalidLegacy {
                spelling_class,
                remediation,
            } => {
                check_assert_eq!(spelling_class, SpellingClass::LegacyLanguageVersionSpelling);
                check_assert_eq!(remediation, CANONICAL_LANGUAGE_VERSION);
            }
            _ => return Err("wrong occurrence class".into()),
        }
        Ok(())
    }

    #[test]
    fn class_for_text_returns_legacy_project_spelling() -> Result<(), Box<dyn std::error::Error>> {
        let result = class_for_text(LEGACY_PROJECT);
        match result {
            OccurrenceClass::InvalidLegacy {
                spelling_class,
                remediation,
            } => {
                check_assert_eq!(spelling_class, SpellingClass::LegacyProjectSpelling);
                check_assert_eq!(remediation, CANONICAL_HYPHEN);
            }
            _ => return Err("wrong occurrence class".into()),
        }
        Ok(())
    }
}
