use super::{START, STATUS, STOP};
use serde_json::{Value, json};

#[derive(Default, Debug, PartialEq)]
pub(super) enum Control {
    #[default]
    Idle,
    Waiting(&'static str),
    Checking(&'static str),
    Changing,
}

impl Control {
    pub(super) fn busy(&self) -> bool {
        *self != Self::Idle
    }

    pub(super) fn begin(&mut self, pending: bool, source: &'static str) -> bool {
        if self.busy() {
            return false;
        }
        *self = if pending {
            Self::Waiting(source)
        } else {
            Self::Checking(source)
        };
        true
    }

    pub(super) fn reply(&mut self, path: &str, status: &Value) -> Option<(&'static str, Value)> {
        match *self {
            // A poll already in flight predates the command. Ask again.
            Self::Waiting(source) => {
                *self = Self::Checking(source);
                Some((STATUS, Value::Null))
            }
            Self::Checking(source) if path == STATUS => {
                let action = match status["state"].as_str() {
                    Some("idle") if status["available"] == true => {
                        Some((START, json!({"source":source})))
                    }
                    Some("recording" | "starting") if source != "system" => status["id"]
                        .as_str()
                        .filter(|id| !id.is_empty())
                        .map(|id| (STOP, json!({"id":id}))),
                    _ => None,
                };
                *self = if action.is_some() {
                    Self::Changing
                } else {
                    Self::Idle
                };
                action
            }
            Self::Changing if matches!(path, START | STOP) => {
                // A missing reply may hide a successful mutation. Never replay it.
                *self = Self::Idle;
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cold_command_reconciles_after_the_existing_poll() {
        let mut control = Control::default();
        assert!(control.begin(true, "both"));
        assert!(!control.begin(true, "both"));
        assert_eq!(
            control.reply(STATUS, &json!({"state":"idle","available":true})),
            Some((STATUS, Value::Null))
        );
        assert_eq!(
            control.reply(STATUS, &json!({"state":"recording","id":"observed"})),
            Some((STOP, json!({"id":"observed"})))
        );
        assert!(!control.begin(true, "both"));
        assert_eq!(control.reply(STOP, &Value::Null), None);
        assert!(!control.busy());
    }
    #[test]
    fn starts_only_after_known_available_idle_status() {
        let mut control = Control::default();
        assert!(control.begin(false, "both"));
        assert_eq!(
            control.reply(STATUS, &json!({"state":"idle","available":true})),
            Some((START, json!({"source":"both"})))
        );
        assert_eq!(control.reply(START, &Value::Null), None);
        assert!(!control.busy());
        for status in [
            Value::Null,
            json!({"state":"idle","available":false}),
            json!({"state":"idle"}),
            json!({"state":"finalizing","id":"x"}),
            json!({"state":"recording"}),
        ] {
            assert!(control.begin(false, "both"));
            assert_eq!(control.reply(STATUS, &status), None);
            assert!(!control.busy());
        }
    }
    #[test]
    fn system_only_never_stops_a_running_session() {
        let mut control = Control::default();
        assert!(control.begin(false, "system"));
        assert_eq!(
            control.reply(STATUS, &json!({"state":"recording","id":"observed"})),
            None
        );
        assert!(!control.busy());
    }
}
