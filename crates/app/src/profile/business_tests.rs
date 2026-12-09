#[cfg(test)]
mod open_status_tests {
    use super::super::business::open_status;
    use backend::{LiveBusinessCategory, LiveBusinessDayHours, LiveBusinessProfile};

    fn profile(hours: Vec<LiveBusinessDayHours>) -> LiveBusinessProfile {
        LiveBusinessProfile {
            description: String::new(),
            email: None,
            websites: Vec::new(),
            categories: Vec::<LiveBusinessCategory>::new(),
            address: None,
            hours_timezone: Some("UTC".to_owned()),
            hours,
        }
    }

    fn day(day: &str, mode: &str, open: Option<u32>, close: Option<u32>) -> LiveBusinessDayHours {
        LiveBusinessDayHours {
            day: day.to_owned(),
            mode: mode.to_owned(),
            open_minutes: open,
            close_minutes: close,
        }
    }

    // 2026-12-01 is a Tuesday; 10:00 UTC that day.
    const TUE_10_UTC: i64 = 1_796_119_200;

    #[test]
    fn open_inside_specific_hours() {
        let p = profile(vec![day("tue", "specific_hours", Some(9 * 60), Some(17 * 60))]);
        let (open, _) = open_status(&p, TUE_10_UTC).expect("hours stated");
        assert!(open, "10:00 is inside 09:00-17:00");
    }

    #[test]
    fn closed_outside_specific_hours() {
        let p = profile(vec![day("tue", "specific_hours", Some(9 * 60), Some(17 * 60))]);
        let (open, _) = open_status(&p, TUE_10_UTC + 8 * 3600).expect("hours stated");
        assert!(!open, "18:00 is outside 09:00-17:00");
    }

    #[test]
    fn open_24h_all_week_reads_open() {
        let p = profile(
            ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
                .iter()
                .map(|d| day(d, "open_24h", None, None))
                .collect(),
        );
        let (open, summary) = open_status(&p, TUE_10_UTC).expect("hours stated");
        assert!(open);
        assert_eq!(summary, "Open 24 hours");
    }

    #[test]
    fn no_hours_no_status() {
        assert!(open_status(&profile(Vec::new()), TUE_10_UTC).is_none());
    }

    #[test]
    fn a_day_with_no_stated_hours_is_closed() {
        let p = profile(vec![day("mon", "specific_hours", Some(9 * 60), Some(17 * 60))]);
        let (open, _) = open_status(&p, TUE_10_UTC).expect("hours stated");
        assert!(!open, "Tuesday has no stated hours");
    }
}

#[cfg(test)]
mod hours_expansion_tests {
    use super::super::business::{hours_chevron, hours_expanded, toggle_hours_expanded};
    use crate::icons::Icon;

    const JID: &str = "6281200000001@s.whatsapp.net";
    const OTHER: &str = "6281200000002@s.whatsapp.net";

    #[test]
    fn hours_start_collapsed() {
        let ctx = eframe::egui::Context::default();
        assert!(!hours_expanded(&ctx, JID), "no click yet: the status row starts collapsed");
    }

    #[test]
    fn toggling_the_status_row_expands_then_collapses() {
        let ctx = eframe::egui::Context::default();
        toggle_hours_expanded(&ctx, JID);
        assert!(hours_expanded(&ctx, JID), "one click reveals the week's hours");
        toggle_hours_expanded(&ctx, JID);
        assert!(!hours_expanded(&ctx, JID), "a second click hides them again");
    }

    #[test]
    fn expansion_is_per_business() {
        let ctx = eframe::egui::Context::default();
        toggle_hours_expanded(&ctx, JID);
        assert!(hours_expanded(&ctx, JID));
        assert!(!hours_expanded(&ctx, OTHER), "another business keeps its own state");
    }

    #[test]
    fn the_chevron_points_down_collapsed_and_up_expanded() {
        assert_eq!(hours_chevron(false), Icon::ChevronDown, "collapsed: expand_more");
        assert_eq!(hours_chevron(true), Icon::ChevronUp, "expanded: expand_less");
    }
}

#[cfg(test)]
mod contact_target_tests {
    use super::super::business::{email_target, website_target};

    #[test]
    fn business_email_opens_only_as_a_plain_address() {
        assert_eq!(email_target("shop@example.com").as_deref(), Some("mailto:shop@example.com"));
        assert_eq!(
            email_target("o'connor@example.com").as_deref(),
            Some("mailto:o'connor@example.com")
        );
        for bad in [
            "shop@example.com?subject=hi&body=there",
            "shop@example.com,other@example.com",
            "shop @example.com",
            "shop@example",
            "@example.com",
            "shop@",
            "shop@@example.com",
            "shop@example.com\nBcc: other@example.com",
        ] {
            assert!(email_target(bad).is_none(), "{bad:?} must render as plain text");
        }
    }

    #[test]
    fn business_website_refuses_controls_and_foreign_schemes() {
        assert_eq!(website_target("example.com").as_deref(), Some("https://example.com"));
        assert_eq!(
            website_target("https://example.com/x").as_deref(),
            Some("https://example.com/x")
        );
        for bad in [
            "file:///etc/passwd",
            "custom://run",
            "exa mple.com",
            "https://example.com/\nfile:///etc/passwd",
            "",
        ] {
            assert!(website_target(bad).is_none(), "{bad:?} must render as plain text");
        }
    }
}
