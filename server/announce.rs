//! Optional Discord announcements for the group calendar.
//!
//! The webhook address lives on the server only (`TAVERNE_DISCORD_WEBHOOK`); clients never see
//! it. A failed announcement is logged and never blocks or undoes a calendar change.
use crate::adventures::{Calendar, Outing, REMINDERS};
use std::{collections::BTreeSet, time::Duration};

#[derive(Clone)]
pub struct Announcer {
    url: Option<String>,
    client: reqwest::Client,
}

/// Only genuine Discord webhook addresses are accepted, so a mistyped setting cannot make the
/// server post calendar content anywhere else.
pub fn valid_webhook(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && matches!(u.host_str(), Some("discord.com" | "discordapp.com"))
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.path().starts_with("/api/webhooks/")
            && u.path().split('/').filter(|part| !part.is_empty()).count() == 4
            && u.fragment().is_none()
    })
}

/// Keeps user text on one line and neutralises Discord markup that could mislead readers.
fn plain(text: &str, max: usize) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '`' | '*' | '_' | '~' | '|' | '<' | '>' | '@' | '#'))
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    cleaned.chars().take(max).collect()
}

/// Discord renders `<t:…>` in each reader's own time zone.
fn when(outing: &Outing) -> String {
    format!("<t:{0}:F> (<t:{0}:R>)", outing.starts)
}

pub fn created(outing: &Outing) -> String {
    let notes = plain(&outing.notes, 300);
    format!(
        "📅 **Nouvelle sortie : {}**\n{}\nProposée par {}.{}\nInscription dans La Taverne, page Calendrier.",
        plain(&outing.dungeon, 100),
        when(outing),
        plain(&outing.organizer, 60),
        if notes.is_empty() {
            String::new()
        } else {
            format!("\n{notes}")
        }
    )
}

pub fn cancelled(outing: &Outing) -> String {
    format!(
        "❌ **Sortie annulée : {}**\nElle était prévue {}.",
        plain(&outing.dungeon, 100),
        when(outing)
    )
}

pub fn reminder(outing: &Outing) -> String {
    let names: Vec<String> = outing
        .confirmed()
        .take(40)
        .map(|s| format!("{} ({})", plain(&s.character, 40), plain(&s.role, 12)))
        .collect();
    format!(
        "⏰ **{} commence {}**\n{} / {} inscrits{}",
        plain(&outing.dungeon, 100),
        format!("<t:{}:R>", outing.starts),
        names.len(),
        outing.size,
        if names.is_empty() {
            ".".to_string()
        } else {
            format!(" : {}.", names.join(", "))
        }
    )
}

/// Outings whose reminder threshold has just been reached. Each threshold is returned once.
pub fn due(calendar: &Calendar, now: i64, fired: &mut BTreeSet<(String, i64)>) -> Vec<Outing> {
    let mut out = vec![];
    for e in &calendar.events {
        let left = e.starts - now;
        if e.cancelled || left <= 0 {
            continue;
        }
        let mut fresh = false;
        for threshold in REMINDERS {
            if left <= threshold && fired.insert((e.id.clone(), threshold)) {
                fresh = true;
            }
        }
        if fresh {
            out.push(e.clone());
        }
    }
    // Forget outings that are over or gone, so the set cannot grow without bound.
    fired.retain(|(id, _)| {
        calendar
            .events
            .iter()
            .any(|e| &e.id == id && !e.cancelled && e.starts > now)
    });
    out
}

impl Announcer {
    pub fn disabled() -> Self {
        Self {
            url: None,
            client: reqwest::Client::new(),
        }
    }
    pub fn from_env() -> Result<Self, String> {
        let url = match std::env::var("TAVERNE_DISCORD_WEBHOOK") {
            Ok(url) if !url.trim().is_empty() => url.trim().to_string(),
            _ => return Ok(Self::disabled()),
        };
        if !valid_webhook(&url) {
            return Err("TAVERNE_DISCORD_WEBHOOK doit être une adresse de webhook Discord (https://discord.com/api/webhooks/…)".into());
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            url: Some(url),
            client,
        })
    }
    pub fn enabled(&self) -> bool {
        self.url.is_some()
    }
    /// Sends in the background. `allowed_mentions` is empty: no text can ping anyone.
    pub fn post(&self, content: String) {
        let Some(url) = self.url.clone() else { return };
        let client = self.client.clone();
        tokio::spawn(async move {
            let body = serde_json::json!({
                "content": content.chars().take(1900).collect::<String>(),
                "allowed_mentions": {"parse": []},
            });
            match client.post(url).json(&body).send().await {
                Ok(response) if response.status().is_success() => {}
                // Never log the address: it is a secret.
                Ok(response) => eprintln!("Annonce Discord refusée : {}", response.status()),
                Err(_) => eprintln!("Annonce Discord impossible : réseau ou délai dépassé"),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adventures::Signup;

    fn outing(starts: i64) -> Outing {
        Outing {
            id: "sortie-1".into(),
            revision: 1,
            owner: "owner".into(),
            organizer: "Brice @everyone".into(),
            dungeon: "Les **Mortemines** `x`".into(),
            starts,
            notes: "Rendez-vous\ndevant <@123> l’entrée".into(),
            cancelled: false,
            signups: vec![Signup {
                actor: "a".into(),
                player: "Brice".into(),
                character: "Groki".into(),
                guid: "Player-1".into(),
                role: "Tank".into(),
                level: 20,
                status: "yes".into(),
            }],
            size: 5,
            caps: None,
        }
    }

    #[test]
    fn only_discord_webhook_addresses_are_accepted() {
        assert!(valid_webhook("https://discord.com/api/webhooks/123456/abc-DEF_token"));
        assert!(valid_webhook("https://discordapp.com/api/webhooks/123456/token"));
        for bad in [
            "http://discord.com/api/webhooks/1/t",
            "https://discord.com.evil.example/api/webhooks/1/t",
            "https://evil.example/api/webhooks/1/t",
            "https://user:pass@discord.com/api/webhooks/1/t",
            "https://discord.com:8443/api/webhooks/1/t",
            "https://discord.com/api/webhooks/1",
            "https://discord.com/channels/1/2",
            "discord.com/api/webhooks/1/t",
            "",
        ] {
            assert!(!valid_webhook(bad), "{bad}");
        }
    }

    #[test]
    fn messages_use_reader_local_time_and_neutralise_markup() {
        let o = outing(1_800_003_600);
        let text = created(&o);
        assert!(text.contains("<t:1800003600:F>"));
        assert!(text.contains("Nouvelle sortie : Les Mortemines x"));
        assert!(text.contains("Proposée par Brice everyone."));
        assert!(text.contains("Rendez-vous devant 123 l’entrée"));
        assert!(!text.contains('@') && !text.contains('`'));
        assert!(cancelled(&o).contains("Sortie annulée : Les Mortemines x"));
        let text = reminder(&o);
        assert!(text.contains("<t:1800003600:R>"));
        assert!(text.contains("1 / 5 inscrits : Groki (Tank)."));
    }

    #[test]
    fn reminders_are_announced_once_per_threshold_and_forgotten_afterwards() {
        let now = 1_800_000_000;
        let mut calendar = Calendar {
            events: vec![outing(now + 2 * 3600)],
        };
        let start = now + 2 * 3600;
        let mut fired = BTreeSet::new();
        assert!(due(&calendar, now, &mut fired).is_empty());
        assert_eq!(due(&calendar, start - 3600, &mut fired).len(), 1);
        assert!(due(&calendar, start - 3500, &mut fired).is_empty());
        assert_eq!(due(&calendar, start - 900, &mut fired).len(), 1);
        assert!(due(&calendar, start - 10, &mut fired).is_empty());
        assert_eq!(fired.len(), 2);
        // Once the outing has started, nothing is kept.
        assert!(due(&calendar, start + 1, &mut fired).is_empty());
        assert!(fired.is_empty());
        // A cancelled outing is never announced.
        calendar.events[0].cancelled = true;
        assert!(due(&calendar, start - 600, &mut fired).is_empty());
    }
}
