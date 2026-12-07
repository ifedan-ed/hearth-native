//! A web screen signed in from the app, and what the server says about
//! app builds.
//!
//! Areas not native yet open as their Hearth web screen inside the app
//! (plan 3.2). The app never puts its own token in a page: it asks Hearth
//! for a one-time ticket (60 seconds, one use) with its session, and the
//! web view posts the ticket as a form to the exchange address, which
//! answers with a short browser session and a redirect to `next`. That
//! browser session is a child of the app's: it ends when the app signs out.

use super::Session;
use hearth_core_api::{Error, types};

/// A ticket for one web view.
#[derive(Debug, Clone, PartialEq)]
pub struct WebTicket {
    /// Where the web view POSTs the form (fields `ticket` and `next`).
    pub exchange_url: String,
    /// The one-time ticket.
    pub ticket: String,
    /// The path the web view lands on.
    pub next: String,
    /// Seconds it waits to be used.
    pub expires_in: u64,
}

/// The server's API version and the oldest build it serves per platform
/// (0: any).
#[derive(Debug, Clone, PartialEq)]
pub struct NativeInfo {
    /// The API version (`X-Hearth-API`).
    pub api: i64,
    /// The oldest iPhone and iPad build.
    pub min_ios: i64,
    /// The oldest Mac build.
    pub min_macos: i64,
    /// The oldest Android build.
    pub min_android: i64,
}

impl Session {
    /// A ticket for a web view that opens `next` (a path of the site).
    pub async fn web_ticket(&self, next: &str) -> Result<WebTicket, Error> {
        let r = self.api.web_ticket(&types::WebTicketInputBody { next: Some(next.into()) }).await;
        let out = self.guard(r)?;
        Ok(WebTicket {
            exchange_url: self.api.site_url("/api/v1/auth/web-ticket/exchange"),
            ticket: out.ticket,
            next: next.into(),
            expires_in: out.expires_in.max(0) as u64,
        })
    }

    /// Sends a problem report to Hearth, which keeps it 30 days for its
    /// administrators (Settings' Report a problem): the app's platform
    /// (`ios`, `android` or `macos`), version and build, the device's kind
    /// (never its name) and the text. Answers the report's id.
    pub async fn send_report(&self, report: &ProblemReport) -> Result<i64, Error> {
        let body = types::AppReportInputBody {
            platform: report.platform.clone(),
            version: report.version.clone(),
            build: report.build.into(),
            device: report.device.clone(),
            text: report.text.clone(),
        };
        let r = self.api.apps_native_report(&body).await;
        Ok(self.guard(r)?.id)
    }

    /// Registers this app's push token for notifications (kind `alert`):
    /// APNs' device token (hex) with its environment on an iPhone, the
    /// app's FCM token (no environment) on Android. Hearth pushes straight
    /// to APNs and FCM and binds the token to this session, so a sign-out
    /// stops the pushes. Hearth Talk's calls have a token of their own
    /// (hearth-core-talk's register_push, kind `voip`).
    pub async fn register_push(&self, platform: &str, token: &str, environment: Option<&str>) -> Result<(), Error> {
        let body = types::PushDeviceBody {
            environment: environment.map(str::to_string),
            kind: Some("alert".into()),
            platform: platform.into(),
            token: token.into(),
        };
        let r = self.api.push_register(&body).await;
        self.guard(r)?;
        Ok(())
    }

    /// The person's newest notifications, newest first, and how many are
    /// unread (the web bell's list and count).
    pub async fn notifications(&self) -> Result<Notifications, Error> {
        let r = self.api.notifications().await;
        let out = self.guard(r)?;
        Ok(Notifications {
            items: out
                .items
                .into_iter()
                .map(|n| Notification {
                    id: n.id,
                    kind: n.kind,
                    subject: n.subject,
                    link: n.link,
                    created_at: n.created_at,
                    read: n.read_at.is_some(),
                })
                .collect(),
            unread: u32::try_from(out.unread).unwrap_or(0),
        })
    }

    /// Marks one notification read (`id`), or every one (`None`).
    pub async fn mark_notifications_read(&self, id: Option<i64>) -> Result<(), Error> {
        let r = self.api.notifications_read(&types::MarkReadInputBody { id }).await;
        self.guard(r)?;
        Ok(())
    }

    /// What the server serves (asked at start, to show "Update Hearth"
    /// before any call fails).
    pub async fn native_info(&self) -> Result<NativeInfo, Error> {
        let out = self.api.apps_native().await?;
        Ok(NativeInfo {
            api: out.api,
            min_ios: out.min_build.ios,
            min_macos: out.min_build.macos,
            min_android: out.min_build.android,
        })
    }
}

/// A problem report as the app sends it (Session::send_report).
pub struct ProblemReport {
    /// `ios`, `android` or `macos`: Hearth's three, iPadOS sending `ios`.
    pub platform: String,
    /// The app's version (`1.5.1`).
    pub version: String,
    /// The app's build number.
    pub build: u32,
    /// The device's kind (iPhone, iPad, Mac, a phone's model).
    pub device: String,
    /// The person's words and the app's error kinds and codes, never names.
    pub text: String,
}

/// The person's notifications as the web's bell shows them.
pub struct Notifications {
    /// Newest first.
    pub items: Vec<Notification>,
    /// How many are unread (all of them, not only those listed).
    pub unread: u32,
}

/// One notification.
pub struct Notification {
    /// Hearth's id (to mark it read).
    pub id: i64,
    /// What it is about (Hearth's kind: share, mention, ...).
    pub kind: String,
    /// Its line.
    pub subject: String,
    /// The path on Hearth it opens (/files/..., /talk/r/...).
    pub link: String,
    /// When it was made (RFC 3339).
    pub created_at: String,
    /// Read already.
    pub read: bool,
}
