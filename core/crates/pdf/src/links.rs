//! The document's links (Link annotations), for the apps that draw pages
//! themselves (Android: a tap on a link follows it). The engine's
//! inspection reads them once at open; here each keeps its page, its box
//! in view space (points, y down, after `/Rotate`: what a tap is placed
//! in) and where it goes: a place in this document (with the height on
//! the page, as the outline's), or a web or mail address. JavaScript,
//! other files, launches and layer changes are no link here: nothing a
//! tap runs or opens beyond the web and mail.

use crate::Pdf;
use crate::outline::top_of;
use pdfcraft_render::{Link, LinkTarget, PageInfo};

/// Where a link goes.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkGo {
    /// A page of this document (0-based) and how far down it, when the
    /// link says.
    Page {
        /// The page, 0-based.
        page: u32,
        /// How far down it, in view-space points.
        top: Option<f64>,
    },
    /// A web (http, https) or mail address.
    Web(String),
}

/// One link on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkEntry {
    /// Its page, 0-based.
    pub page: u32,
    /// Its box in view space: [x0, y0, x1, y1], y down.
    pub rect: [f64; 4],
    /// Where it goes.
    pub go: LinkGo,
}

impl Pdf {
    /// The links on `page` (0-based), in the page's order.
    pub fn links_on(&self, page: u32) -> Vec<LinkEntry> {
        self.links.iter().filter(|l| l.page == page).cloned().collect()
    }
}

/// The engine's links as entries; those that go nowhere a tap may follow
/// are left out.
pub(crate) fn collect(links: &[Link], pages: &[PageInfo]) -> Vec<LinkEntry> {
    links
        .iter()
        .filter_map(|l| {
            let info = pages.get(l.page)?;
            let go = match &l.target {
                LinkTarget::Page(p, view) => {
                    let to = pages.get(*p)?;
                    LinkGo::Page { page: u32::try_from(*p).ok()?, top: top_of(view, to) }
                }
                LinkTarget::Uri(u) if web(u) => LinkGo::Web(u.trim().to_owned()),
                _ => return None,
            };
            let [x0, y0, x1, y1] = l.rect;
            let a = info.user_to_view(x0, y0);
            let b = info.user_to_view(x1, y1);
            let rect = [
                f64::from(a[0].min(b[0])),
                f64::from(a[1].min(b[1])),
                f64::from(a[0].max(b[0])),
                f64::from(a[1].max(b[1])),
            ];
            Some(LinkEntry { page: u32::try_from(l.page).ok()?, rect, go })
        })
        .collect()
}

/// Whether an address is one a tap may open: the web or mail (as the web
/// app's links: ui/markdown's safeHref).
pub(crate) fn web(u: &str) -> bool {
    let u = u.trim();
    let lower = u.get(..8).unwrap_or(u).to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:"))
        && !u.chars().any(char::is_whitespace)
}
