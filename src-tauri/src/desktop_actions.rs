//! Strict native-side navigation policy. This is not OS scheme registration.
use crate::shell_policy::Service;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixedDestination { Workflow, Console }

impl FixedDestination {
    pub fn service(self) -> Service {
        match self { Self::Workflow => Service::Workflow, Self::Console => Service::Console }
    }
}

/// Accept exact canonical local routes only; no external URL, query, or argument.
pub fn parse_deep_link(raw: &str) -> Option<FixedDestination> {
    match raw {
        "pidailey://workflow" | "pidailey://workflow/" => Some(FixedDestination::Workflow),
        "pidailey://console" | "pidailey://console/" => Some(FixedDestination::Console),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_destinations_only() {
        for (raw, service) in [
            ("pidailey://workflow", Service::Workflow), ("pidailey://workflow/", Service::Workflow),
            ("pidailey://console", Service::Console), ("pidailey://console/", Service::Console),
        ] { assert_eq!(parse_deep_link(raw).unwrap().service(), service); }
        for raw in ["", "pidailey://workflow?x=1", "pidailey://workflow/#run",
            "pidailey://workflow/other", "pidailey://user@workflow", "pidailey://console:443",
            "pidailey://%77orkflow", "pidailey://WORKFLOW", "pidailey://workflow.evil.example",
            "pidailey://workflow\\evil", "pidailey://workflow%00", "https://workflow.pidailey.workers.dev/",
            "file:///tmp/a", "shell:cmd", " pidailey://workflow", "pidailey://console
"] {
            assert_eq!(parse_deep_link(raw), None, "{raw:?}");
        }
    }
}
