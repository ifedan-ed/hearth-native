//! Form fields (AcroForm): reading them, and filling them as the
//! server's `form_fill` does (the engine's `SetFieldValue`, several at
//! once as one change, appearances drawn again so every viewer shows the
//! values).
//!
//! The engine runs a field's own scripts (beyond Acrobat's AF functions,
//! which it does itself) with a JavaScript engine the apps do not carry;
//! a form with such scripts is refused here ([`PdfError::NeedsScripts`])
//! rather than filled differently from the web.

use crate::geometry::check_finite;
use crate::{CommentStyle, Pdf, PdfError};
use pdfcraft_annot::{FillMark, Shape};
use pdfcraft_forms::{Field, FieldValue};

/// What kind of field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Typed text.
    Text,
    /// A box ticked or not.
    CheckBox,
    /// One of a group of buttons.
    Radio,
    /// A drop-down list (perhaps with typing).
    Combo,
    /// A list (perhaps several chosen).
    List,
    /// A button that does something (not filled).
    PushButton,
    /// A place to sign (signed elsewhere, not filled).
    Signature,
}

/// One choice of a combo or list box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldOption {
    /// The value written into the file.
    pub export: String,
    /// What the field shows.
    pub label: String,
}

/// Where a field is drawn (a field can be drawn in several places).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldWidget {
    /// The page, 0-based.
    pub page: u32,
    /// Its box in view space.
    pub rect: [f64; 4],
    /// Check boxes and radio buttons: the state that turns this one on,
    /// what [`FieldInput::Radio`] names.
    pub on_state: Option<String>,
}

/// A form field.
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    /// Its full name (`parent.child`), what a fill names.
    pub name: String,
    /// Its kind.
    pub kind: FieldKind,
    /// Its value: the text, the chosen state, or the chosen options.
    pub value: Vec<String>,
    /// The choices of a combo or list box.
    pub options: Vec<FieldOption>,
    /// It cannot be changed.
    pub read_only: bool,
    /// It must be filled.
    pub required: bool,
    /// Text over several lines.
    pub multiline: bool,
    /// A list where several may be chosen.
    pub multi_select: bool,
    /// The most characters a text takes.
    pub max_len: Option<u32>,
    /// The tooltip (`/TU`), the field's label for screen readers.
    pub tooltip: Option<String>,
    /// Where it is drawn, in tab order.
    pub widgets: Vec<FieldWidget>,
    /// Its scripts need JavaScript: the apps cannot fill it.
    pub needs_scripts: bool,
}

/// A value to fill in, by the field's kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldInput {
    /// A text field's text.
    Text(String),
    /// A check box ticked or not.
    Check(bool),
    /// A radio group's choice by export value or on-state name, or none.
    Radio(Option<String>),
    /// A combo or list box's chosen export values (several only for a
    /// multi-select list; none clears it).
    Choice(Vec<String>),
}

/// Marks for printed boxes that have no interactive form field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormMark {
    /// A check mark.
    Tick,
    /// Two crossing strokes.
    Cross,
    /// A filled circle.
    Dot,
}

impl Pdf {
    /// Puts a mark at a press. A tick on a real checkbox toggles its value
    /// so the form and the picture cannot disagree. On paper, use the
    /// engine's 12-point Fill & Sign stamps, one undoable comment each.
    pub fn mark_box(&mut self, page: u32, at: [f64; 2], mark: FormMark, author: &str) -> Result<(), PdfError> {
        check_finite(&at)?;
        let p = self.page(page)?;
        if mark == FormMark::Tick
            && let Some(field) = self.form_fields().into_iter().find(|f| {
                f.kind == FieldKind::CheckBox
                    && f.widgets.iter().any(|w| {
                        let [x0, y0, x1, y1] = w.rect;
                        w.page == page && (x0..=x1).contains(&at[0]) && (y0..=y1).contains(&at[1])
                    })
            })
        {
            if field.read_only {
                return Err(PdfError::BadValue { field: field.name, reason: "This checkbox is read only".into() });
            }
            let on = field.value.first().is_some_and(|v| v != "Off");
            return self.fill(&[(field.name, FieldInput::Check(!on))]);
        }

        let (w, h) = (f64::from(p.width), f64::from(p.height));
        let side = 12.0_f64.min(w).min(h);
        if side <= 0.0 {
            return Err(PdfError::Invalid("the page has no room for a mark".into()));
        }
        let left = (at[0] - side / 2.0).clamp(0.0, w - side);
        let top = (at[1] - side / 2.0).clamp(0.0, h - side);
        let rect = self.rect_to_user(page, [left, top, left + side, top + side])?;
        let mark = match mark {
            FormMark::Tick => FillMark::Check,
            FormMark::Cross => FillMark::Cross,
            FormMark::Dot => FillMark::Dot,
        };
        self.add_comment(page, Shape::Mark { rect, mark }, CommentStyle::default(), "", author)?;
        Ok(())
    }

    /// The form's fields, in the engine's order.
    pub fn form_fields(&self) -> Vec<FormField> {
        pdfcraft_forms::fields(&self.cos).iter().map(|f| self.public_field(f)).collect()
    }

    /// Fills fields, all as one change: if one value is refused, none is
    /// written. Refused for an XFA form, a signed PDF not agreed to, a
    /// document that forbids filling, and a form whose scripts need
    /// JavaScript.
    pub fn fill(&mut self, values: &[(String, FieldInput)]) -> Result<(), PdfError> {
        if values.is_empty() {
            return Err(PdfError::Invalid("nothing to fill".into()));
        }
        self.may_change("filling in form fields", |p| p.fill_forms())?;
        let fields = pdfcraft_forms::fields(&self.cos);
        // The engine's calculations run over the whole form: a script
        // anywhere in it may answer this change.
        if let Some(f) = fields.iter().find(|f| needs_scripts(f)) {
            return Err(PdfError::NeedsScripts(f.name.clone()));
        }
        // In the order of the names, as the server fills them (Hearth sends
        // the values as a JSON object, which reaches the engine sorted by
        // name): the fields' new appearances are numbered in that order, so
        // the same values give the same bytes whatever order they came in.
        let mut values: Vec<&(String, FieldInput)> = values.iter().collect();
        values.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some(w) = values.windows(2).find(|w| w[0].0 == w[1].0) {
            return Err(PdfError::Invalid(format!("the field {:?} is filled twice", w[0].0)));
        }
        self.change(|next| {
            for (name, input) in values {
                let field =
                    fields.iter().find(|f| &f.name == name).ok_or_else(|| PdfError::NoSuchField(name.clone()))?;
                let value = value_for(field, input)?;
                pdfcraft_forms::set_value(next, name, &value)
                    .map_err(|e| PdfError::BadValue { field: name.clone(), reason: e.to_string() })?;
            }
            Ok(())
        })
    }

    /// The engine's field as this crate's.
    pub(crate) fn public_field(&self, f: &Field) -> FormField {
        use pdfcraft_forms::flags;
        let widgets = f
            .widgets
            .iter()
            .filter_map(|w| {
                let page = u32::try_from(w.page?).ok()?;
                let r = w.rect.map(|v| v as f32);
                Some(FieldWidget { page, rect: self.rect_to_view(page, r).ok()?, on_state: w.on_state.clone() })
            })
            .collect();
        FormField {
            name: f.name.clone(),
            kind: kind_of(f.kind),
            value: f.value.clone(),
            options: f
                .options
                .iter()
                .map(|(export, label)| FieldOption { export: export.clone(), label: label.clone() })
                .collect(),
            read_only: f.read_only(),
            required: f.has(flags::REQUIRED),
            multiline: f.has(flags::MULTILINE),
            multi_select: f.has(flags::MULTI_SELECT),
            max_len: f.max_len.and_then(|m| u32::try_from(m).ok()),
            tooltip: f.tooltip.clone(),
            widgets,
            needs_scripts: needs_scripts(f),
        }
    }
}

/// Whether the field has scripts only a JavaScript engine runs (the AF
/// functions the engine runs itself are not counted).
fn needs_scripts(f: &Field) -> bool {
    let s = &f.actions.scripts;
    !f.actions.unsupported.is_empty()
        || s.format.is_some()
        || s.keystroke.is_some()
        || s.validate.is_some()
        || s.calculate.is_some()
}

/// The engine's value for `input` in field `f`, as the server's
/// `form_fill` reads its JSON (a radio choice names an export value first,
/// then an on state).
fn value_for(f: &Field, input: &FieldInput) -> Result<FieldValue, PdfError> {
    use pdfcraft_forms::FieldKind as K;
    let wrong = |what: &str| PdfError::BadValue { field: f.name.clone(), reason: what.to_owned() };
    Ok(match (f.kind, input) {
        (K::Text, FieldInput::Text(t)) => FieldValue::Text(t.clone()),
        (K::CheckBox, FieldInput::Check(b)) => FieldValue::Check(*b),
        (K::Radio, FieldInput::Radio(None)) => FieldValue::Radio(None),
        (K::Radio, FieldInput::Radio(Some(s))) => {
            FieldValue::Radio(Some(f.state_for_export(s).unwrap_or(s).to_owned()))
        }
        (K::Combo | K::List, FieldInput::Choice(c)) => FieldValue::Choice(c.clone()),
        (K::PushButton | K::Signature, _) => return Err(wrong("this field is not filled in")),
        _ => return Err(wrong("the value is not of the field's kind")),
    })
}

/// The engine's kind as this crate's.
fn kind_of(k: pdfcraft_forms::FieldKind) -> FieldKind {
    use pdfcraft_forms::FieldKind as K;
    match k {
        K::Text => FieldKind::Text,
        K::CheckBox => FieldKind::CheckBox,
        K::Radio => FieldKind::Radio,
        K::Combo => FieldKind::Combo,
        K::List => FieldKind::List,
        K::PushButton => FieldKind::PushButton,
        K::Signature => FieldKind::Signature,
    }
}

/// Whether a signature field of `doc` holds a signature (`/V`).
pub(crate) fn is_signed(doc: &pdfcraft_cos::Document) -> bool {
    pdfcraft_forms::fields(doc).iter().any(|f| holds_signature(doc, f))
}

/// Whether `f` is a signature field holding a signature (`/V`, a
/// signature dictionary).
pub(crate) fn holds_signature(doc: &pdfcraft_cos::Document, f: &Field) -> bool {
    f.kind == pdfcraft_forms::FieldKind::Signature
        && doc.get(f.obj).as_dict().and_then(|d| d.get(b"V")).is_some_and(|v| doc.resolve(v).as_dict().is_some())
}
