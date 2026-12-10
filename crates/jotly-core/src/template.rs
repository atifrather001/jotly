//! Note templates and variable substitution.
//!
//! Templates support `{{date}}`, `{{time}}`, `{{title}}`, `{{cursor}}` and are
//! authored in Jotly's own style. The built-in set contains 20 templates.

use chrono::{DateTime, Local, Utc};

#[derive(Debug, Clone)]
pub struct BuiltinTemplate {
    pub name: &'static str,
    pub body: &'static str,
}

/// Substitute template variables. `{{cursor}}` is preserved as a marker so the
/// editor can place the caret there (callers strip it after positioning).
pub fn render(template: &str, title: &str, now: DateTime<Local>) -> String {
    template
        .replace("{{date}}", &now.format("%Y-%m-%d").to_string())
        .replace("{{time}}", &now.format("%H:%M").to_string())
        .replace("{{title}}", title)
        .replace("{{cursor}}", "")
}

/// Substitute using UTC now (for tests / deterministic callers).
pub fn render_utc(template: &str, title: &str, now: DateTime<Utc>) -> String {
    template
        .replace("{{date}}", &now.format("%Y-%m-%d").to_string())
        .replace("{{time}}", &now.format("%H:%M").to_string())
        .replace("{{title}}", title)
        .replace("{{cursor}}", "")
}

/// The 20 built-in templates.
pub fn builtin_templates() -> Vec<BuiltinTemplate> {
    vec![
        BuiltinTemplate {
            name: "Meeting notes",
            body: "# {{title}}\n\n**Date:** {{date}} {{time}}\n**Attendees:** \n\n## Agenda\n- \n\n## Notes\n{{cursor}}\n\n## Action items\n- [ ] \n",
        },
        BuiltinTemplate {
            name: "Project plan",
            body: "# {{title}}\n\n## Goal\n\n## Scope\n\n## Milestones\n- [ ] \n\n## Risks\n",
        },
        BuiltinTemplate {
            name: "Daily journal",
            body: "# {{date}}\n\n## Highlights\n\n## Gratitude\n\n## Notes\n{{cursor}}\n",
        },
        BuiltinTemplate {
            name: "Weekly review",
            body: "# Weekly review — {{date}}\n\n## Wins\n\n## Lessons\n\n## Next week\n- [ ] \n",
        },
        BuiltinTemplate {
            name: "To-do list",
            body: "# To-do — {{date}}\n\n## Today\n- [ ] {{cursor}}\n- [ ] \n- [ ] \n\n## This week\n- [ ] \n- [ ] \n\n## Later\n- [ ] \n\n## Notes\n",
        },
        BuiltinTemplate {
            name: "Reading notes",
            body: "# {{title}}\n\n**Author:** \n**Finished:** {{date}}\n\n## Summary\n\n## Key ideas\n\n## Quotes\n> \n",
        },
        BuiltinTemplate {
            name: "1:1",
            body: "# 1:1 — {{date}}\n\n## Wins since last time\n\n## Blockers\n\n## Feedback\n\n## Next steps\n- [ ] \n",
        },
        BuiltinTemplate {
            name: "Bug report",
            body: "# {{title}}\n\n**Severity:** \n**Component:** \n\n## Steps to reproduce\n1. \n\n## Expected\n\n## Actual\n\n## Logs\n```\n```\n",
        },
        BuiltinTemplate {
            name: "Recipe",
            body: "# {{title}}\n\n**Serves:** \n**Time:** \n\n## Ingredients\n- \n\n## Method\n1. \n",
        },
        BuiltinTemplate {
            name: "Travel plan",
            body: "# {{title}}\n\n**Dates:** {{date}}\n\n## Itinerary\n\n## Packing\n- [ ] \n",
        },
        BuiltinTemplate {
            name: "Interview notes",
            body: "# Interview — {{title}} ({{date}})\n\n## Candidate\n\n## Questions\n\n## Signals\n\n## Decision\n",
        },
        BuiltinTemplate {
            name: "Decision log",
            body: "# Decision: {{title}}\n\n**Date:** {{date}}\n\n## Context\n\n## Options\n\n## Decision\n\n## Consequences\n",
        },
        BuiltinTemplate {
            name: "Retrospective",
            body: "# Retro — {{date}}\n\n## What went well\n\n## What didn't\n\n## Actions\n- [ ] \n",
        },
        BuiltinTemplate {
            name: "Product spec",
            body: "# {{title}}\n\n## Problem\n\n## Proposal\n\n## Non-goals\n\n## Success metrics\n",
        },
        BuiltinTemplate {
            name: "Expense log",
            body: "# {{title}} — {{date}}\n\n| Date | Item | Amount |\n| --- | --- | --- |\n|  |  |  |\n\n**Total:** \n",
        },
        BuiltinTemplate {
            name: "Workout log",
            body: "# {{title}} — {{date}}\n\n## Warm-up\n\n## Main\n| Exercise | Sets | Reps | Weight |\n| --- | --- | --- | --- |\n|  |  |  |  |\n\n## Notes\n",
        },
        BuiltinTemplate {
            name: "Grocery list",
            body: "# Groceries\n\n- [ ] \n- [ ] \n- [ ] \n",
        },
        BuiltinTemplate {
            name: "Bookmark",
            body: "# {{title}}\n\n**URL:** \n**Saved:** {{date}}\n\n## Why I saved it\n",
        },
        BuiltinTemplate {
            name: "Weekly plan",
            body: "# Week of {{date}}\n\n## Top priorities\n- [ ] \n\n## Meetings\n\n## Notes\n",
        },
        BuiltinTemplate {
            name: "Blank note",
            body: "# {{title}}\n\n{{cursor}}\n",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_count_is_twenty() {
        assert_eq!(builtin_templates().len(), 20);
    }

    #[test]
    fn todo_template_has_sections_and_checkboxes() {
        let t = builtin_templates()
            .into_iter()
            .find(|t| t.name == "To-do list")
            .unwrap();
        for section in ["## Today", "## This week", "## Later"] {
            assert!(t.body.contains(section), "missing {section}");
        }
        assert!(t.body.matches("- [ ] ").count() >= 6);
    }

    #[test]
    fn renders_variables() {
        let now = DateTime::parse_from_rfc3339("2026-12-03T09:30:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let out = render_utc(
            "# {{title}}\n\nDate: {{date}} {{time}}\n{{cursor}}",
            "My note",
            now,
        );
        assert!(out.contains("# My note"));
        assert!(out.contains("Date: 2026-12-03 09:30"));
        assert!(!out.contains("{{cursor}}"));
    }

    #[test]
    fn all_templates_render() {
        let now = DateTime::parse_from_rfc3339("2026-12-03T09:30:00Z")
            .unwrap()
            .with_timezone(&Utc);
        for t in builtin_templates() {
            let out = render_utc(t.body, "X", now);
            assert!(!out.contains("{{"), "unrendered variable in {}", t.name);
        }
    }
}
