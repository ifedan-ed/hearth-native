//! New Typst documents (Files' New, as the web's NewTypst): where one
//! starts from. The texts are Hearth's own (typst/templates in Hearth's
//! repository, and the web's blank page in
//! web/src/screens/files/typst/templates.ts), copied at Hearth commit
//! 135420ae into ../typst/, so the apps make the same documents offline
//! as the web does. They change with Hearth's in a commit of their own.

/// Where a new Typst document starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypstTemplate {
    /// A title on an A4 page.
    Blank,
    /// A letter.
    Letter,
    /// A report.
    Report,
    /// A CV.
    Cv,
}

impl TypstTemplate {
    /// The document's text.
    pub fn text(self) -> &'static str {
        match self {
            TypstTemplate::Blank => include_str!("../typst/blank.typ"),
            TypstTemplate::Letter => include_str!("../typst/letter.typ"),
            TypstTemplate::Report => include_str!("../typst/report.typ"),
            TypstTemplate::Cv => include_str!("../typst/cv.typ"),
        }
    }
}

/// `name` as a Typst file's name: trimmed, ".typ" once (the web's rule).
pub fn typst_file_name(name: &str) -> String {
    let t = name.trim();
    let stem = if t.to_lowercase().ends_with(".typ") { &t[..t.len() - 4] } else { t };
    format!("{stem}.typ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_end_in_typ_once() {
        assert_eq!(typst_file_name(" Essay "), "Essay.typ");
        assert_eq!(typst_file_name("Essay.TYP"), "Essay.typ");
    }

    #[test]
    fn every_template_is_a_document() {
        for t in [TypstTemplate::Blank, TypstTemplate::Letter, TypstTemplate::Report, TypstTemplate::Cv] {
            assert!(t.text().contains("#set"), "{t:?}");
        }
    }
}
