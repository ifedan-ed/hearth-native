//! A kept-both copy's name, as Hearth's web app names one (uniqueName in
//! web/src/screens/files/paths.ts): `name (2).ext`, `name (3).ext` and so
//! on, the first that no entry of the folder has, compared without case.

use std::collections::HashSet;

/// `a.tar.gz` -> (`a.tar`, `.gz`); `.profile` and `noext` have none.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// The copy's name of `name`, kept beside it in a folder whose entries
/// are `taken`. `name` itself is taken (that is the conflict), so the
/// first answer is `name (2).ext`.
pub(crate) fn keep_both_name<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: HashSet<String> = taken.into_iter().map(str::to_lowercase).collect();
    let (stem, ext) = split_extension(name);
    (2..)
        .map(|i| format!("{stem} ({i}){ext}"))
        .find(|c| !taken.contains(&c.to_lowercase()))
        .expect("an unbounded range has a free name")
}

/// The next free name after `name` in a folder whose entries are
/// `taken`, `name` itself having just been refused: as [`keep_both_name`],
/// but a name already numbered ("IMG (2).jpg") goes on from past its
/// number ("IMG (3).jpg"), never back to a lower one (the device may not
/// know every name Hearth has: going back would ask for one refused
/// before, again and again).
pub(crate) fn next_numbered<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: HashSet<String> = taken.into_iter().map(str::to_lowercase).collect();
    let (stem, ext) = split_extension(name);
    let (base, from) = numbered_stem(stem).map(|(b, n)| (b, n + 1)).unwrap_or((stem, 2));
    (from..)
        .map(|i| format!("{base} ({i}){ext}"))
        .find(|c| !taken.contains(&c.to_lowercase()))
        .expect("an unbounded range has a free name")
}

/// `IMG (3)` -> (`IMG`, 3); None for a stem not ending in " (n)", n >= 2.
fn numbered_stem(stem: &str) -> Option<(&str, u32)> {
    let inner = stem.strip_suffix(')')?;
    let open = inner.rfind(" (")?;
    let n: u32 = inner[open + 2..].parse().ok()?;
    (n >= 2).then(|| (&stem[..open], n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_are_numbered_as_the_web_numbers_them() {
        assert_eq!(keep_both_name("Budget.xlsx", []), "Budget (2).xlsx");
        assert_eq!(keep_both_name("notes", ["notes", "NOTES (2)"]), "notes (3)");
        assert_eq!(keep_both_name("a.tar.gz", ["a.tar (2).gz"]), "a.tar (3).gz");
        assert_eq!(keep_both_name(".profile", []), ".profile (2)");
    }

    #[test]
    fn a_numbered_name_goes_on_from_its_number() {
        assert_eq!(next_numbered("IMG.jpg", ["IMG.jpg"]), "IMG (2).jpg");
        assert_eq!(next_numbered("IMG (2).jpg", ["IMG.jpg", "IMG (2).jpg"]), "IMG (3).jpg");
        assert_eq!(next_numbered("Plan (1).pdf", ["Plan (1).pdf"]), "Plan (1) (2).pdf");
        assert_eq!(next_numbered("notes (2)", ["notes (2)", "notes (3)"]), "notes (4)");
        // Never back to a lower number the device does not know is taken.
        assert_eq!(next_numbered("IMG (3).jpg", ["IMG (3).jpg"]), "IMG (4).jpg");
    }
}
